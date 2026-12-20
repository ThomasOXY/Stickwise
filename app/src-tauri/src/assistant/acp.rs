//! A small Agent Client Protocol client: newline-delimited JSON-RPC over
//! the agent's stdio. Stickwise advertises no file or terminal access,
//! refuses such requests, and allows only its own MCP tools when the agent
//! asks for permission.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use serde_json::{Value, json};

/// Prefix of Stickwise's tools as Claude Code names them.
const OUR_TOOLS: &str = "mcp__stickwise__";
/// How long setup requests may take (starting Claude Code can be slow).
const SETUP_TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum AcpEvent {
    Text { text: String },
    Thought { text: String },
    ToolCall { id: String, name: String, title: String, status: String },
    ToolUpdate { id: String, status: String },
    /// The agent wanted a tool that is not Stickwise's; refused.
    Rejected { title: String },
    Quota { status: Value },
    Auth { status: Value },
    /// The agent process ended; the last lines it wrote to stderr.
    Exited { detail: String },
    /// An event of the app itself, queued behind the agent's so the window
    /// sees them in order (the end of a turn after its last text).
    App { value: Value },
}

/// A stdio MCP server for `session/new`.
pub struct McpStdio {
    pub name: String,
    pub command: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
}

type Reply = Result<Value, String>;
type Pending = Arc<Mutex<HashMap<u64, Sender<Reply>>>>;
type Writer = Arc<Mutex<Box<dyn Write + Send>>>;

pub struct AcpClient {
    writer: Writer,
    pending: Pending,
    next_id: AtomicU64,
    closed: Arc<AtomicBool>,
    child: Mutex<Option<Child>>,
}

/// Whether a permission request is for one of Stickwise's tools.
fn allowed(tool_call: &Value) -> bool {
    let name = tool_call.pointer("/_meta/claudeCode/toolName").and_then(Value::as_str).unwrap_or("");
    name.starts_with(OUR_TOOLS)
}

fn stopped() -> String {
    i18n::t!("app.assistant.stopped")
}

fn send(writer: &Writer, msg: &Value) -> Result<(), String> {
    let mut w = writer.lock().unwrap();
    writeln!(w, "{msg}").and_then(|_| w.flush()).map_err(|e| format!("agent pipe: {e}"))
}

fn text_of(update: &Value) -> String {
    update.pointer("/content/text").and_then(Value::as_str).unwrap_or("").to_string()
}

fn str_at(v: &Value, ptr: &str) -> String {
    v.pointer(ptr).and_then(Value::as_str).unwrap_or("").to_string()
}

impl AcpClient {
    /// Start the agent process (stdin/stdout piped, stderr kept for errors).
    pub fn start(mut cmd: Command, events: Sender<AcpEvent>) -> std::io::Result<AcpClient> {
        let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
        let stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let stderr = child.stderr.take().unwrap();
        let tail = Arc::new(Mutex::new(String::new()));
        let t = tail.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                let mut s = t.lock().unwrap();
                s.push_str(&line);
                s.push('\n');
                if s.len() > 4000 {
                    let cut = s.len() - 3000;
                    let cut = (cut..s.len()).find(|&i| s.is_char_boundary(i)).unwrap_or(s.len());
                    s.drain(..cut);
                }
            }
        });
        let client = Self::with_tail(stdout, stdin, events, tail);
        *client.child.lock().unwrap() = Some(child);
        Ok(client)
    }

    /// Talk to an agent over any pipe pair (tests use a socket pair).
    #[cfg(test)]
    pub fn over(reader: impl Read + Send + 'static, writer: impl Write + Send + 'static, events: Sender<AcpEvent>) -> AcpClient {
        Self::with_tail(reader, writer, events, Arc::new(Mutex::new(String::new())))
    }

    fn with_tail(reader: impl Read + Send + 'static, writer: impl Write + Send + 'static, events: Sender<AcpEvent>, tail: Arc<Mutex<String>>) -> AcpClient {
        let writer: Writer = Arc::new(Mutex::new(Box::new(writer)));
        let pending: Pending = Arc::default();
        let closed = Arc::new(AtomicBool::new(false));
        let (w, p, c) = (writer.clone(), pending.clone(), closed.clone());
        std::thread::Builder::new()
            .name("assistant-acp".into())
            .spawn(move || {
                for line in BufReader::new(reader).lines() {
                    let Ok(line) = line else { break };
                    let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
                    Self::dispatch(&msg, &w, &p, &events);
                }
                c.store(true, Ordering::SeqCst);
                // Let the stderr reader catch up: its last lines say why.
                std::thread::sleep(Duration::from_millis(150));
                let detail = tail.lock().unwrap().trim().to_string();
                let last: Vec<&str> = detail.lines().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect();
                let message = if last.is_empty() { stopped() } else { format!("{}\n{}", stopped(), last.join("\n")) };
                for (_, tx) in p.lock().unwrap().drain() {
                    let _ = tx.send(Err(message.clone()));
                }
                let _ = events.send(AcpEvent::Exited { detail });
            })
            .expect("spawn ACP reader");
        AcpClient { writer, pending, next_id: AtomicU64::new(1), closed, child: Mutex::new(None) }
    }

    fn dispatch(msg: &Value, writer: &Writer, pending: &Pending, events: &Sender<AcpEvent>) {
        let method = msg.get("method").and_then(Value::as_str);
        let id = msg.get("id").filter(|v| !v.is_null());
        let Some(method) = method else {
            // A response to one of our requests.
            if let Some(n) = id.and_then(Value::as_u64)
                && let Some(tx) = pending.lock().unwrap().remove(&n)
            {
                let reply = match msg.get("error") {
                    Some(e) => Err(e.get("message").and_then(Value::as_str).unwrap_or("agent error").to_string()),
                    None => Ok(msg.get("result").cloned().unwrap_or(Value::Null)),
                };
                let _ = tx.send(reply);
            }
            return;
        };
        let params = msg.get("params").cloned().unwrap_or(Value::Null);
        match (method, id) {
            ("session/update", None) => {
                let u = &params["update"];
                let ev = match u.get("sessionUpdate").and_then(Value::as_str).unwrap_or("") {
                    "agent_message_chunk" => Some(AcpEvent::Text { text: text_of(u) }),
                    "agent_thought_chunk" => Some(AcpEvent::Thought { text: text_of(u) }),
                    "tool_call" => Some(AcpEvent::ToolCall {
                        id: str_at(u, "/toolCallId"),
                        name: str_at(u, "/_meta/claudeCode/toolName"),
                        title: str_at(u, "/title"),
                        status: u.get("status").and_then(Value::as_str).unwrap_or("pending").to_string(),
                    }),
                    "tool_call_update" => u.get("status").and_then(Value::as_str).map(|s| AcpEvent::ToolUpdate { id: str_at(u, "/toolCallId"), status: s.to_string() }),
                    _ => None,
                };
                if let Some(ev) = ev {
                    let _ = events.send(ev);
                }
            }
            ("session/request_permission", Some(id)) => {
                let tc = &params["toolCall"];
                let ok = allowed(tc);
                let kind = if ok { "allow_once" } else { "reject_once" };
                let options = params["options"].as_array().cloned().unwrap_or_default();
                let option = options.iter().find(|o| o["kind"] == kind).or_else(|| options.iter().find(|o| o["kind"].as_str().is_some_and(|k| k.starts_with(if ok { "allow" } else { "reject" }))));
                let outcome = match option.and_then(|o| o["optionId"].as_str()) {
                    Some(opt) => json!({"outcome": "selected", "optionId": opt}),
                    None => json!({"outcome": "cancelled"}),
                };
                if !ok {
                    let _ = events.send(AcpEvent::Rejected { title: str_at(tc, "/title") });
                }
                let _ = send(writer, &json!({"jsonrpc": "2.0", "id": id, "result": {"outcome": outcome}}));
            }
            (_, Some(id)) => {
                // fs/*, terminal/*, and anything else the client did not offer.
                let _ = send(writer, &json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": format!("{method} is not available in Stickwise")}}));
            }
            ("quota/status_update" | "_quota/status_update", None) => {
                let _ = events.send(AcpEvent::Quota { status: params });
            }
            ("auth/status_update", None) => {
                let _ = events.send(AcpEvent::Auth { status: params });
            }
            _ => {}
        }
    }

    fn request(&self, method: &str, params: Value, timeout: Option<Duration>) -> Result<Value, String> {
        if self.closed.load(Ordering::SeqCst) {
            return Err(stopped());
        }
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = mpsc::channel();
        self.pending.lock().unwrap().insert(id, tx);
        if let Err(e) = send(&self.writer, &json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})) {
            self.pending.lock().unwrap().remove(&id);
            return Err(e);
        }
        // The reader may have ended between the check and the insert.
        if self.closed.load(Ordering::SeqCst) {
            self.pending.lock().unwrap().remove(&id);
            return Err(stopped());
        }
        let reply = match timeout {
            Some(t) => rx.recv_timeout(t).map_err(|_| format!("{method}: no answer from the assistant")),
            None => rx.recv().map_err(|_| stopped()),
        };
        self.pending.lock().unwrap().remove(&id);
        reply?
    }

    /// `initialize`, without file or terminal capabilities. Returns the agent's answer.
    pub fn initialize(&self) -> Result<Value, String> {
        self.request(
            "initialize",
            json!({
                "protocolVersion": 1,
                "clientCapabilities": {"fs": {"readTextFile": false, "writeTextFile": false}, "terminal": false},
                "clientInfo": {"name": "stickwise", "version": env!("CARGO_PKG_VERSION")},
            }),
            Some(SETUP_TIMEOUT),
        )
    }

    /// Start a session with these config choices (`model`, `effort`, …;
    /// the agent skips any it refuses). Returns its id and config options.
    pub fn new_session(&self, cwd: &Path, mcp: &McpStdio, meta: Value, config: &[(String, String)]) -> Result<(String, Value), String> {
        let env: Vec<Value> = mcp.env.iter().map(|(k, v)| json!({"name": k, "value": v})).collect();
        let mut params = json!({
            "cwd": cwd,
            "mcpServers": [{"name": mcp.name, "command": mcp.command, "args": mcp.args, "env": env}],
        });
        if !config.is_empty() {
            params["configOptions"] = config.iter().map(|(k, v)| json!({"configId": k, "value": v})).collect();
        }
        if !meta.is_null() {
            params["_meta"] = meta;
        }
        let r = self.request("session/new", params, Some(SETUP_TIMEOUT))?;
        let id = r.get("sessionId").and_then(Value::as_str).map(str::to_string).ok_or_else(|| "session/new: no session id".to_string())?;
        Ok((id, r.get("configOptions").cloned().unwrap_or(Value::Null)))
    }

    /// The config options a new session would have, without starting one.
    pub fn session_options(&self, cwd: &Path, meta: Value) -> Result<Value, String> {
        let mut params = json!({"cwd": cwd});
        if !meta.is_null() {
            params["_meta"] = meta;
        }
        let r = self.request("session/options", params, Some(SETUP_TIMEOUT))?;
        Ok(r.get("configOptions").cloned().unwrap_or(Value::Null))
    }

    /// Change a config option of a live session; returns all its options.
    pub fn set_config_option(&self, session: &str, id: &str, value: &str) -> Result<Value, String> {
        let r = self.request("session/set_config_option", json!({"sessionId": session, "configId": id, "value": value}), Some(SETUP_TIMEOUT))?;
        Ok(r.get("configOptions").cloned().unwrap_or(Value::Null))
    }

    /// One turn; blocks until the agent ends it. Returns the stop reason.
    pub fn prompt(&self, session: &str, text: &str) -> Result<String, String> {
        let r = self.request("session/prompt", json!({"sessionId": session, "prompt": [{"type": "text", "text": text}]}), None)?;
        Ok(r.get("stopReason").and_then(Value::as_str).unwrap_or("end_turn").to_string())
    }

    pub fn cancel(&self, session: &str) {
        let _ = send(&self.writer, &json!({"jsonrpc": "2.0", "method": "session/cancel", "params": {"sessionId": session}}));
    }

    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    /// End the agent process now (a turn that hangs, a new chat). A prompt
    /// still waiting then fails.
    pub fn kill(&self) {
        if let Some(child) = self.child.lock().unwrap().as_mut() {
            let _ = child.kill();
        }
    }
}

impl Drop for AcpClient {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.lock().unwrap().take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixStream;
    use std::sync::mpsc::Receiver;

    /// A scripted agent on the other end of a socket pair.
    struct Fake {
        lines: std::io::Lines<BufReader<UnixStream>>,
        out: UnixStream,
    }

    impl Fake {
        fn recv(&mut self) -> Value {
            serde_json::from_str(&self.lines.next().unwrap().unwrap()).unwrap()
        }
        fn send(&mut self, v: Value) {
            writeln!(self.out, "{v}").unwrap();
        }
        fn reply(&mut self, req: &Value, result: Value) {
            self.send(json!({"jsonrpc": "2.0", "id": req["id"], "result": result}));
        }
        fn update(&mut self, u: Value) {
            self.send(json!({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": "s1", "update": u}}));
        }
    }

    fn pair() -> (AcpClient, Receiver<AcpEvent>, Fake) {
        let (a, b) = UnixStream::pair().unwrap();
        let (tx, rx) = mpsc::channel();
        let client = AcpClient::over(a.try_clone().unwrap(), a, tx);
        let fake = Fake { lines: BufReader::new(b.try_clone().unwrap()).lines(), out: b };
        (client, rx, fake)
    }

    fn permission(id: u64, tool: &str) -> Value {
        json!({"jsonrpc": "2.0", "id": id, "method": "session/request_permission", "params": {
            "sessionId": "s1",
            "toolCall": {"toolCallId": "t", "title": tool, "_meta": {"claudeCode": {"toolName": tool}}},
            "options": [{"optionId": "yes", "kind": "allow_once", "name": "Allow"}, {"optionId": "no", "kind": "reject_once", "name": "Reject"}],
        }})
    }

    #[test]
    fn full_turn_with_policy() {
        let (client, events, mut fake) = pair();
        let agent = std::thread::spawn(move || {
            let init = fake.recv();
            assert_eq!(init["method"], "initialize");
            assert_eq!(init["params"]["clientCapabilities"]["terminal"], false);
            fake.reply(&init, json!({"protocolVersion": 1}));
            let new = fake.recv();
            assert_eq!(new["params"]["mcpServers"][0]["env"][0]["name"], "K");
            assert_eq!(new["params"]["_meta"]["claudeCode"]["options"]["tools"], json!([]));
            assert_eq!(new["params"]["configOptions"], json!([{"configId": "model", "value": "haiku"}]));
            fake.reply(&new, json!({"sessionId": "s1"}));
            let prompt = fake.recv();
            assert_eq!(prompt["params"]["prompt"][0]["text"], "find techno");
            fake.update(json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "Hel"}}));
            fake.update(json!({"sessionUpdate": "tool_call", "toolCallId": "c1", "title": "search", "status": "pending", "_meta": {"claudeCode": {"toolName": "mcp__stickwise__stickwise_search_tracks"}}}));
            fake.update(json!({"sessionUpdate": "tool_call_update", "toolCallId": "c1", "status": "completed"}));
            // Built-in tool: refused. Ours: allowed. A file read: not offered.
            fake.send(permission(100, "Read"));
            assert_eq!(fake.recv()["result"]["outcome"]["optionId"], "no");
            fake.send(permission(101, "mcp__stickwise__stickwise_ping"));
            assert_eq!(fake.recv()["result"]["outcome"]["optionId"], "yes");
            fake.send(json!({"jsonrpc": "2.0", "id": 102, "method": "fs/read_text_file", "params": {"path": "/etc/passwd"}}));
            assert_eq!(fake.recv()["error"]["code"], -32601);
            fake.update(json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "lo"}}));
            fake.reply(&prompt, json!({"stopReason": "end_turn"}));
        });
        client.initialize().unwrap();
        let mcp = McpStdio { name: "stickwise".into(), command: "/x".into(), args: vec![], env: vec![("K".into(), "V".into())] };
        let (s, _) = client.new_session(Path::new("/tmp"), &mcp, json!({"claudeCode": {"options": {"tools": []}}}), &[("model".into(), "haiku".into())]).unwrap();
        assert_eq!(client.prompt(&s, "find techno").unwrap(), "end_turn");
        agent.join().unwrap();
        let got: Vec<AcpEvent> = events.try_iter().take(5).collect();
        assert_eq!(
            got,
            vec![
                AcpEvent::Text { text: "Hel".into() },
                AcpEvent::ToolCall { id: "c1".into(), name: "mcp__stickwise__stickwise_search_tracks".into(), title: "search".into(), status: "pending".into() },
                AcpEvent::ToolUpdate { id: "c1".into(), status: "completed".into() },
                AcpEvent::Rejected { title: "Read".into() },
                AcpEvent::Text { text: "lo".into() },
            ]
        );
    }

    #[test]
    fn agent_exit_mid_prompt_is_an_error() {
        let (client, events, mut fake) = pair();
        let agent = std::thread::spawn(move || {
            let prompt = fake.recv();
            assert_eq!(prompt["method"], "session/prompt");
            drop(fake); // the agent dies
        });
        assert!(client.prompt("s1", "hi").is_err());
        agent.join().unwrap();
        assert!(matches!(events.recv_timeout(Duration::from_secs(2)).unwrap(), AcpEvent::Exited { .. }));
        assert!(client.is_closed());
        assert!(client.prompt("s1", "again").is_err(), "no hang after the agent is gone");
    }

    #[test]
    fn only_our_mcp_tools_are_allowed() {
        assert!(allowed(&json!({"_meta": {"claudeCode": {"toolName": "mcp__stickwise__stickwise_search_tracks"}}})));
        assert!(!allowed(&json!({"title": "mcp__stickwise__x", "_meta": {"claudeCode": {"toolName": "Bash"}}})));
        assert!(!allowed(&json!({"title": "mcp__stickwise__x"})), "the title is the agent's text, not trusted");
        assert!(!allowed(&json!({"_meta": {"claudeCode": {"toolName": "mcp__stickwisefake__x"}}})));
    }
}
