//! Stickwise's tools as an MCP server. The agent starts the app again as
//! `Stickwise --mcp-bridge`, which only relays stdio to a Unix socket the
//! running app listens on; the first line it sends is a secret token, so
//! nothing else on the machine can call the tools.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Value, json};

/// Env vars that tell the bridge where to connect.
pub const SOCKET_ENV: &str = "STICKWISE_MCP_SOCKET";
pub const TOKEN_ENV: &str = "STICKWISE_MCP_TOKEN";
pub const BRIDGE_ARG: &str = "--mcp-bridge";

/// Runs a tool: Ok(text) or Err(message for the model).
pub type OnCall = dyn Fn(&str, &Value) -> Result<String, String> + Send + Sync;

/// Answer one MCP message; `None` for notifications.
pub fn handle(msg: &Value, tools: &dyn Fn(&str, &Value) -> Result<String, String>) -> Option<Value> {
    let id = msg.get("id")?.clone();
    let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
    let params = msg.get("params").cloned().unwrap_or(Value::Null);
    let result = match method {
        "initialize" => json!({
            "protocolVersion": params.get("protocolVersion").and_then(Value::as_str).unwrap_or("2025-06-18"),
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "stickwise", "version": env!("CARGO_PKG_VERSION")},
            "instructions": "Tools over the DJ's Stickwise library. Track ids come from search results; changes to playlists wait for the DJ to confirm them.",
        }),
        "ping" => json!({}),
        "tools/list" => json!({"tools": super::tools::tool_list()}),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            let (text, is_error) = match tools(name, &args) {
                Ok(t) => (t, false),
                Err(e) => (e, true),
            };
            json!({"content": [{"type": "text", "text": text}], "isError": is_error})
        }
        _ => return Some(json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": format!("method not found: {method}")}})),
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

pub struct McpServer {
    pub socket: PathBuf,
    pub token: String,
}

fn random_token() -> io::Result<String> {
    let mut b = [0u8; 24];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut b)?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

impl McpServer {
    /// Listen on `dir/mcp.sock` (the folder is made private to the user).
    pub fn start(dir: &Path, on_call: Arc<OnCall>) -> io::Result<McpServer> {
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
        // The folder may be in /tmp: it must be ours.
        use std::os::unix::fs::MetadataExt;
        if std::fs::symlink_metadata(dir)?.uid() != unsafe { libc::getuid() } {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, format!("{} belongs to another user", dir.display())));
        }
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
        let socket = dir.join("mcp.sock");
        let _ = std::fs::remove_file(&socket);
        let listener = UnixListener::bind(&socket)?;
        std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o600))?;
        let token = random_token()?;
        let expected = token.clone();
        std::thread::Builder::new().name("assistant-mcp".into()).spawn(move || {
            for conn in listener.incoming() {
                let Ok(conn) = conn else { continue };
                let (on_call, expected) = (on_call.clone(), expected.clone());
                let _ = std::thread::Builder::new().name("assistant-mcp-conn".into()).spawn(move || serve(conn, &expected, &*on_call));
            }
        })?;
        Ok(McpServer { socket, token })
    }
}

fn serve(conn: UnixStream, token: &str, on_call: &OnCall) {
    let Ok(mut out) = conn.try_clone() else { return };
    let mut lines = BufReader::new(conn).lines();
    match lines.next() {
        Some(Ok(first)) if first.trim() == token => {}
        _ => return,
    }
    for line in lines {
        let Ok(line) = line else { return };
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(msg) => handle(&msg, on_call),
            Err(_) => Some(json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": "parse error"}})),
        };
        if let Some(reply) = reply
            && writeln!(out, "{reply}").and_then(|_| out.flush()).is_err()
        {
            return;
        }
    }
}

/// Relay between `input`/`output` and the app's socket until either side ends.
pub fn bridge(socket: &Path, token: &str, input: impl Read + Send + 'static, mut output: impl Write) -> io::Result<()> {
    let mut stream = UnixStream::connect(socket)?;
    writeln!(stream, "{token}")?;
    let mut up = stream.try_clone()?;
    std::thread::spawn(move || {
        let mut input = input;
        let _ = io::copy(&mut input, &mut up);
        let _ = up.shutdown(std::net::Shutdown::Write);
    });
    let mut buf = [0u8; 8192];
    loop {
        let n = stream.read(&mut buf)?;
        if n == 0 {
            return Ok(());
        }
        output.write_all(&buf[..n])?;
        output.flush()?;
    }
}

/// `Stickwise --mcp-bridge`: never returns.
pub fn run_bridge() -> ! {
    let socket = std::env::var_os(SOCKET_ENV).map(PathBuf::from);
    let token = std::env::var(TOKEN_ENV).unwrap_or_default();
    let code = match socket {
        Some(s) if !token.is_empty() => match bridge(&s, &token, io::stdin(), io::stdout()) {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("stickwise bridge: {e}");
                1
            }
        },
        _ => {
            eprintln!("stickwise bridge: {SOCKET_ENV} and {TOKEN_ENV} must be set");
            2
        }
    };
    std::process::exit(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn echo(name: &str, args: &Value) -> Result<String, String> {
        if name == "bad" { Err("nope".into()) } else { Ok(format!("{name}:{args}")) }
    }

    #[test]
    fn answers_mcp_methods() {
        let r = handle(&json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-03-26"}}), &echo).unwrap();
        assert_eq!(r["result"]["protocolVersion"], "2025-03-26");
        assert_eq!(r["result"]["serverInfo"]["name"], "stickwise");
        assert!(handle(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}), &echo).is_none());
        let r = handle(&json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}), &echo).unwrap();
        assert!(r["result"]["tools"].as_array().unwrap().iter().any(|t| t["name"] == "stickwise_search_tracks"));
        let r = handle(&json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "x", "arguments": {"a": 1}}}), &echo).unwrap();
        assert_eq!(r["result"]["content"][0]["text"], "x:{\"a\":1}");
        assert_eq!(r["result"]["isError"], false);
        let r = handle(&json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {"name": "bad"}}), &echo).unwrap();
        assert_eq!(r["result"]["isError"], true);
        let r = handle(&json!({"jsonrpc": "2.0", "id": 5, "method": "resources/list"}), &echo).unwrap();
        assert_eq!(r["error"]["code"], -32601);
    }

    fn server() -> (tempfile::TempDir, McpServer) {
        let dir = tempfile::Builder::new().prefix("sw").tempdir_in("/tmp").unwrap();
        let s = McpServer::start(&dir.path().join("a"), Arc::new(echo)).unwrap();
        (dir, s)
    }

    #[test]
    fn rejects_a_wrong_token() {
        let (_dir, s) = server();
        let mode = std::fs::metadata(&s.socket).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        let mut c = UnixStream::connect(&s.socket).unwrap();
        // One write: the server may close right after the first line.
        let _ = c.write_all(format!("wrong\n{}\n", json!({"jsonrpc": "2.0", "id": 1, "method": "ping"})).as_bytes());
        let mut out = String::new();
        c.read_to_string(&mut out).unwrap();
        assert_eq!(out, "", "closed without answering");
    }

    #[test]
    fn bridge_round_trip() {
        let (_dir, s) = server();
        let input = format!("{}\n{}\n", json!({"jsonrpc": "2.0", "id": 1, "method": "ping"}), json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": "t"}}));
        let mut out = Vec::new();
        bridge(&s.socket, &s.token, io::Cursor::new(input.into_bytes()), &mut out).unwrap();
        let lines: Vec<Value> = String::from_utf8(out).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0]["id"], 1);
        assert_eq!(lines[1]["result"]["content"][0]["text"], "t:{}");
    }
}
