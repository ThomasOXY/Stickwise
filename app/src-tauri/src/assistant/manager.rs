//! Runs the assistant: installs the ACP adapter, starts Claude Code on the
//! DJ's own login with no tools but Stickwise's, streams the chat to the
//! window, and holds playlist changes until the DJ confirms them.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager};

use super::acp::{AcpClient, AcpEvent, McpStdio};
use super::mcp::{self, McpServer};
use super::tools::{self, Snapshot, ToolCtx, ToolOutcome, ViewContext, WriteAction};
use crate::library_cmds::LibState;

/// The adapter version M0 was checked with.
pub const ADAPTER: &str = "@agentclientprotocol/claude-agent-acp@0.118.1";
const ADAPTER_ENTRY: &str = "node_modules/@agentclientprotocol/claude-agent-acp/dist/index.js";
/// How long a playlist change waits for the DJ.
const CONFIRM_TIMEOUT: Duration = Duration::from_secs(600);
const EVENT: &str = "assistant:event";

/// Claude Code options for every session: no built-in tools, none of the
/// DJ's settings or plugins, and no MCP servers but Stickwise's.
pub fn claude_meta() -> Value {
    json!({"claudeCode": {"options": {"tools": [], "settingSources": [], "strictMcpConfig": true}}})
}

// ---------- confirmations ----------

#[derive(Debug, PartialEq)]
pub enum Decision {
    Approved,
    Declined,
    TimedOut,
}

/// Playlist changes waiting for the DJ.
#[derive(Default)]
pub struct Broker {
    next: AtomicU64,
    waiting: Mutex<HashMap<u64, Sender<bool>>>,
}

impl Broker {
    pub fn open(&self) -> (u64, Receiver<bool>) {
        let id = self.next.fetch_add(1, Ordering::SeqCst) + 1;
        let (tx, rx) = mpsc::channel();
        self.waiting.lock().unwrap().insert(id, tx);
        (id, rx)
    }

    /// False if nothing waits under this id any more.
    pub fn answer(&self, id: u64, approve: bool) -> bool {
        match self.waiting.lock().unwrap().remove(&id) {
            Some(tx) => tx.send(approve).is_ok(),
            None => false,
        }
    }

    pub fn decline_all(&self) {
        for (_, tx) in self.waiting.lock().unwrap().drain() {
            let _ = tx.send(false);
        }
    }

    pub fn wait(&self, id: u64, rx: &Receiver<bool>, timeout: Duration) -> Decision {
        let d = match rx.recv_timeout(timeout) {
            Ok(true) => Decision::Approved,
            Ok(false) | Err(RecvTimeoutError::Disconnected) => Decision::Declined,
            Err(RecvTimeoutError::Timeout) => Decision::TimedOut,
        };
        self.waiting.lock().unwrap().remove(&id);
        d
    }
}

// ---------- prompts ----------

/// Sent hidden before the DJ's first message of a chat.
pub fn preamble(lang: &str) -> String {
    let language = match lang {
        "cs" => "Czech",
        "de" => "German",
        _ => "English",
    };
    format!(
        "You are the assistant inside Stickwise, a DJ's library and set-prep app. You help the DJ find tracks in their own library and build, check and order sets and playlists.\n\
         Rules:\n\
         - Only use the stickwise_* tools. You know the library only through them; never invent tracks, keys or BPMs. Keep the ids of tracks you found for later tool calls.\n\
         - Keys are Camelot (8A, 9B). Harmonic neighbours: same key, ±1 on the wheel, the relative key (A↔B), +2 for an energy boost. Energy is 1–10.\n\
         - Creating or changing a playlist or set waits for the DJ to confirm in the app; say what you are proposing and why, then call the tool. If the DJ declines, do not retry the same change.\n\
         - The app adds a [Stickwise view] note to each message with what the DJ has open; use it when they say \"this set\" or \"these tracks\".\n\
         - Answer in {language} unless the DJ writes in another language. Be brief. List tracks as: Artist – Title (key, BPM, energy) [#id] — the app turns [#id] into a link to the track."
    )
}

/// The [Stickwise view] note: what is open, in a few lines.
pub fn view_note(view: &ViewContext, data: &Snapshot) -> String {
    let name = |id: Option<i64>| {
        id.and_then(|id| data.playlist_ref(id)).map(|p| format!("{} \"{}\" (id {})", if p.is_set { "set" } else { "playlist" }, p.name, p.id))
    };
    let mut lines = Vec::new();
    if let Some(open) = name(view.playlist_id) {
        lines.push(format!("Open: {open}"));
    }
    if !view.selected_track_ids.is_empty() {
        let ids: Vec<String> = view.selected_track_ids.iter().take(50).map(i64::to_string).collect();
        lines.push(format!("Selected track ids: {}", ids.join(", ")));
    }
    if let Some(set) = name(view.studio_set_id) {
        let tr = view.studio_transition.map(|t| format!(", transition {}", t + 1)).unwrap_or_default();
        lines.push(format!("Mix studio: {set}{tr}"));
    }
    if lines.is_empty() {
        lines.push("Nothing open.".into());
    }
    format!("[Stickwise view]\n{}", lines.join("\n"))
}

pub fn build_prompt(text: &str, note: &str, first: Option<&str>) -> String {
    match first {
        Some(pre) => format!("{pre}\n\n{note}\n\n{text}"),
        None => format!("{note}\n\n{text}"),
    }
}

// ---------- finding programs ----------

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default()
}

/// A program from the usual places, else from the DJ's login shell (apps
/// started from the Dock do not get the shell's PATH).
fn find_program(name: &str, extra: &[PathBuf]) -> Option<PathBuf> {
    let mut places: Vec<PathBuf> = extra.to_vec();
    places.extend([PathBuf::from("/opt/homebrew/bin").join(name), PathBuf::from("/usr/local/bin").join(name)]);
    if let Some(p) = places.into_iter().find(|p| p.is_file()) {
        return Some(p);
    }
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
    let out = Command::new(shell).args(["-lc", &format!("command -v {name}")]).output().ok()?;
    let line = String::from_utf8_lossy(&out.stdout).lines().last()?.trim().to_string();
    let p = PathBuf::from(line);
    p.is_absolute().then_some(p).filter(|p| p.is_file())
}

fn node() -> Option<PathBuf> {
    let h = home();
    find_program("node", &[h.join(".volta/bin/node")])
}

fn claude() -> Option<PathBuf> {
    let h = home();
    find_program("claude", &[h.join(".local/bin/claude"), h.join(".claude/local/claude")])
}

/// PATH for child processes: the folder of `node` first.
fn path_with(node: &Path) -> String {
    let mut parts = vec![node.parent().unwrap_or(Path::new("/")).display().to_string()];
    parts.extend(["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"].map(String::from));
    parts.join(":")
}

// ---------- state ----------

struct Agent {
    client: Arc<AcpClient>,
    session: Option<String>,
}

pub struct Assistant {
    dir: PathBuf,
    agent: Mutex<Option<Agent>>,
    busy: Mutex<bool>,
    view: Arc<Mutex<ViewContext>>,
    broker: Arc<Broker>,
    mcp: Mutex<Option<McpServer>>,
    install: Mutex<Option<u32>>,
    auth: Arc<Mutex<Option<Value>>>,
    backfill: std::sync::atomic::AtomicBool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub node: bool,
    pub claude: bool,
    pub adapter: bool,
    pub installing: Option<u32>,
    /// From the agent, once it has started: `authenticated` etc.
    pub auth: Option<Value>,
    pub busy: bool,
}

fn emit(app: &AppHandle, v: Value) {
    let _ = app.emit(EVENT, v);
}

impl Assistant {
    pub fn new(app_data: &Path) -> Assistant {
        Assistant {
            dir: app_data.join("assistant"),
            agent: Mutex::new(None),
            busy: Mutex::new(false),
            view: Arc::default(),
            broker: Arc::default(),
            mcp: Mutex::new(None),
            install: Mutex::new(None),
            auth: Arc::default(),
            backfill: std::sync::atomic::AtomicBool::new(false),
        }
    }

    fn adapter_dir(&self) -> PathBuf {
        self.dir.join("adapter")
    }

    fn adapter_entry(&self) -> PathBuf {
        self.adapter_dir().join(ADAPTER_ENTRY)
    }

    pub fn status(&self) -> Status {
        Status {
            node: node().is_some(),
            claude: claude().is_some(),
            adapter: self.adapter_entry().is_file(),
            installing: *self.install.lock().unwrap(),
            auth: self.auth.lock().unwrap().clone(),
            busy: *self.busy.lock().unwrap(),
        }
    }

    /// The tool callback for the MCP server.
    fn on_call(app: AppHandle, view: Arc<Mutex<ViewContext>>, broker: Arc<Broker>) -> Arc<mcp::OnCall> {
        Arc::new(move |name: &str, args: &Value| {
            let data = {
                let lib = app.state::<LibState>();
                let lib = lib.0.lock().map_err(|e| e.to_string())?;
                Snapshot::load(&lib)?
            };
            let view = view.lock().unwrap().clone();
            let plan = |t: &library::Track| crate::library_cmds::plan_track(&app, t);
            match tools::run_tool(name, args, &ToolCtx { data: &data, plan_track: &plan, view: &view }) {
                ToolOutcome::Done(s) => Ok(s),
                ToolOutcome::Error(e) => Err(e),
                ToolOutcome::NeedsConfirm(action) => Self::confirm(&app, &broker, action, &data),
            }
        })
    }

    fn confirm(app: &AppHandle, broker: &Broker, action: WriteAction, data: &Snapshot) -> Result<String, String> {
        let preview = action.preview(data)?;
        let (id, rx) = broker.open();
        emit(app, json!({"type": "confirm", "id": id, "preview": preview}));
        let decision = broker.wait(id, &rx, CONFIRM_TIMEOUT);
        let outcome = match decision {
            Decision::Approved => {
                let lib = app.state::<LibState>();
                let mut lib = lib.0.lock().map_err(|e| e.to_string())?;
                action.apply(&mut lib)
            }
            Decision::Declined => Err("The DJ declined this change; nothing was changed.".into()),
            Decision::TimedOut => Err("The DJ did not answer; nothing was changed.".into()),
        };
        let state = match (&decision, &outcome) {
            (Decision::Approved, Ok(_)) => "applied",
            (Decision::Approved, Err(_)) => "failed",
            (Decision::Declined, _) => "declined",
            (Decision::TimedOut, _) => "expired",
        };
        emit(app, json!({"type": "confirmDone", "id": id, "state": state}));
        if outcome.is_ok() {
            let _ = app.emit("library-changed", ());
        }
        outcome
    }

    /// Start the agent and a session if there is none.
    fn ensure_agent(&self, app: &AppHandle) -> Result<(Arc<AcpClient>, String, bool), String> {
        let mut slot = self.agent.lock().unwrap();
        if slot.as_ref().is_some_and(|a| a.client.is_closed()) {
            *slot = None;
        }
        if slot.is_none() {
            let node = node().ok_or_else(|| i18n::t!("app.assistant.noNode"))?;
            let claude = claude().ok_or_else(|| i18n::t!("app.assistant.noClaude"))?;
            let entry = self.adapter_entry();
            if !entry.is_file() {
                return Err(i18n::t!("app.assistant.noAdapter"));
            }
            let workspace = self.dir.join("workspace");
            std::fs::create_dir_all(&workspace).map_err(|e| e.to_string())?;
            let mut cmd = Command::new(&node);
            cmd.arg(&entry)
                .current_dir(&workspace)
                .env("PATH", path_with(&node))
                .env("CLAUDE_CODE_EXECUTABLE", &claude)
                .env("MCP_TOOL_TIMEOUT", (CONFIRM_TIMEOUT.as_millis() + 60_000).to_string());
            let (tx, rx) = mpsc::channel();
            let client = Arc::new(AcpClient::start(cmd, tx).map_err(|e| e.to_string())?);
            Self::forward(app.clone(), rx, self.auth.clone());
            client.initialize()?;
            *slot = Some(Agent { client, session: None });
        }
        let agent = slot.as_mut().unwrap();
        let fresh = agent.session.is_none();
        if fresh {
            let server = {
                let mut m = self.mcp.lock().unwrap();
                if m.is_none() {
                    *m = Some(McpServer::start(&self.dir.join("run"), Self::on_call(app.clone(), self.view.clone(), self.broker.clone())).map_err(|e| e.to_string())?);
                }
                let s = m.as_ref().unwrap();
                (s.socket.clone(), s.token.clone())
            };
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let stdio = McpStdio {
                name: "stickwise".into(),
                command: exe.display().to_string(),
                args: vec![mcp::BRIDGE_ARG.into()],
                env: vec![(mcp::SOCKET_ENV.into(), server.0.display().to_string()), (mcp::TOKEN_ENV.into(), server.1)],
            };
            agent.session = Some(agent.client.new_session(&self.dir.join("workspace"), &stdio, claude_meta())?);
        }
        Ok((agent.client.clone(), agent.session.clone().unwrap(), fresh))
    }

    /// Agent events → the window.
    fn forward(app: AppHandle, rx: Receiver<AcpEvent>, auth: Arc<Mutex<Option<Value>>>) {
        std::thread::spawn(move || {
            for ev in rx {
                if let AcpEvent::Auth { status } = &ev {
                    *auth.lock().unwrap() = Some(status.clone());
                }
                emit(&app, serde_json::to_value(&ev).unwrap_or(Value::Null));
            }
        });
    }

    pub fn send(self: &Arc<Self>, app: AppHandle, text: String, view: ViewContext) -> Result<(), String> {
        {
            let mut busy = self.busy.lock().unwrap();
            if *busy {
                return Err(i18n::t!("app.assistant.busy"));
            }
            *busy = true;
        }
        *self.view.lock().unwrap() = view.clone();
        if !self.backfill.swap(true, Ordering::SeqCst) {
            backfill_energy(app.clone());
        }
        let me = self.clone();
        std::thread::spawn(move || {
            emit(&app, json!({"type": "status", "state": "connecting"}));
            let result = me.ensure_agent(&app).and_then(|(client, session, fresh)| {
                emit(&app, json!({"type": "status", "state": "working"}));
                let note = {
                    let lib = app.state::<LibState>();
                    let lib = lib.0.lock().map_err(|e| e.to_string())?;
                    view_note(&view, &Snapshot::load(&lib)?)
                };
                let pre = fresh.then(|| preamble(i18n::lang()));
                client.prompt(&session, &build_prompt(&text, &note, pre.as_deref()))
            });
            *me.busy.lock().unwrap() = false;
            match result {
                Ok(stop) => emit(&app, json!({"type": "done", "stopReason": stop})),
                Err(e) => {
                    // A turn that never reached the agent: let the next one start fresh.
                    let mut agent = me.agent.lock().unwrap();
                    if agent.as_ref().is_some_and(|a| a.client.is_closed()) {
                        *agent = None;
                    }
                    drop(agent);
                    emit(&app, json!({"type": "error", "message": e}));
                }
            }
        });
        Ok(())
    }

    pub fn cancel(&self) {
        self.broker.decline_all();
        if let Some(a) = self.agent.lock().unwrap().as_ref()
            && let Some(s) = &a.session
        {
            a.client.cancel(s);
        }
    }

    /// New chat: the next message opens a new session.
    pub fn reset(&self) {
        self.cancel();
        if let Some(a) = self.agent.lock().unwrap().as_mut() {
            a.session = None;
        }
    }

    pub fn confirm_answer(&self, id: u64, approve: bool) -> bool {
        self.broker.answer(id, approve)
    }

    /// npm-install the adapter into the app's folder, as a job.
    pub fn install(self: &Arc<Self>, app: AppHandle) -> Result<u32, String> {
        let node = node().ok_or_else(|| i18n::t!("app.assistant.noNode"))?;
        let npm = node.with_file_name("npm");
        let npm = if npm.is_file() { npm } else { find_program("npm", &[]).ok_or_else(|| i18n::t!("app.assistant.noNode"))? };
        let id = {
            let mut running = self.install.lock().unwrap();
            if let Some(id) = *running {
                return Ok(id);
            }
            let (id, _) = app.state::<crate::jobs::Jobs>().start();
            *running = Some(id);
            id
        };
        let mut ev = crate::dto::JobEvent {
            id,
            label: i18n::t!("app.assistant.installLabel"),
            state: "running",
            files_total: 1,
            bytes_total: 1,
            current: ADAPTER.into(),
            phase: "assistant".into(),
            ..Default::default()
        };
        let _ = app.emit("job", ev.clone());
        let me = self.clone();
        std::thread::spawn(move || {
            let dir = me.adapter_dir();
            let result = std::fs::create_dir_all(&dir).map_err(|e| e.to_string()).and_then(|()| {
                let out = Command::new(&npm)
                    .args(["install", "--prefix"])
                    .arg(&dir)
                    .args(["--no-audit", "--no-fund", "--omit=dev", "--loglevel=error", ADAPTER])
                    .env("PATH", path_with(&node))
                    .output()
                    .map_err(|e| e.to_string())?;
                if out.status.success() && me.adapter_entry().is_file() {
                    Ok(())
                } else {
                    let err = String::from_utf8_lossy(&out.stderr);
                    Err(err.lines().rev().take(6).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n"))
                }
            });
            *me.install.lock().unwrap() = None;
            app.state::<crate::jobs::Jobs>().finish(id);
            ev.state = if result.is_ok() { "done" } else { "error" };
            ev.files_done = 1;
            ev.bytes_done = 1;
            ev.current = String::new();
            ev.message = result.err().unwrap_or_else(|| i18n::t!("app.assistant.installed"));
            let _ = app.emit("job", ev);
            emit(&app, json!({"type": "installed"}));
        });
        Ok(id)
    }
}

/// Compute the waveform energy of tracks that lack it, so searches by
/// energy work for tracks without a Mixed In Key tag. Runs once per launch,
/// in the background, as a job.
fn backfill_energy(app: AppHandle) {
    std::thread::spawn(move || {
        let tracks: Vec<library::Track> = {
            let lib = app.state::<LibState>();
            let Ok(lib) = lib.0.lock() else { return };
            let Ok(ids) = lib.tracks_missing_energy_calc() else { return };
            let ids: std::collections::HashSet<i64> = ids.into_iter().collect();
            lib.tracks().unwrap_or_default().into_iter().filter(|t| ids.contains(&t.id)).collect()
        };
        if tracks.is_empty() {
            return;
        }
        let jobs = app.state::<crate::jobs::Jobs>();
        let (id, cancel) = jobs.start();
        let mut ev = crate::dto::JobEvent {
            id,
            label: i18n::t!("app.assistant.energyLabel"),
            state: "running",
            files_total: tracks.len(),
            bytes_total: tracks.len() as u64,
            phase: "energy".into(),
            ..Default::default()
        };
        let _ = app.emit("job", ev.clone());
        for (i, chunk) in tracks.chunks(20).enumerate() {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            // Computed without the library held; stored in one short lock.
            let found: Vec<(i64, f64)> = chunk
                .iter()
                .map(|t| (t.id, crate::library_cmds::plan_track_energy(&app, t).1.unwrap_or(-1.0)))
                .collect();
            if let Ok(lib) = app.state::<LibState>().0.lock() {
                for (tid, e) in found {
                    let _ = lib.set_energy_calc(tid, e);
                }
            }
            let done = ((i + 1) * 20).min(tracks.len());
            ev.files_done = done;
            ev.bytes_done = done as u64;
            ev.fraction = Some(done as f64 / tracks.len() as f64);
            let _ = app.emit("job", ev.clone());
        }
        jobs.finish(id);
        ev.state = if cancel.load(Ordering::Relaxed) { "cancelled" } else { "done" };
        ev.message = i18n::t!("app.assistant.energyDone");
        let _ = app.emit("job", ev);
    });
}

// ---------- commands ----------

type Shared = Arc<Assistant>;

#[tauri::command]
pub async fn assistant_status(state: tauri::State<'_, Shared>) -> Result<Status, String> {
    let s = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || s.status()).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn assistant_install(app: AppHandle, state: tauri::State<'_, Shared>) -> Result<u32, String> {
    state.inner().install(app)
}

#[tauri::command]
pub async fn assistant_send(app: AppHandle, state: tauri::State<'_, Shared>, text: String, view: ViewContext) -> Result<(), String> {
    if text.trim().is_empty() {
        return Ok(());
    }
    state.inner().send(app, text, view)
}

#[tauri::command]
pub async fn assistant_cancel(state: tauri::State<'_, Shared>) -> Result<(), String> {
    state.cancel();
    Ok(())
}

#[tauri::command]
pub async fn assistant_reset(state: tauri::State<'_, Shared>) -> Result<(), String> {
    state.reset();
    Ok(())
}

#[tauri::command]
pub async fn assistant_confirm(state: tauri::State<'_, Shared>, id: u64, approve: bool) -> Result<bool, String> {
    Ok(state.confirm_answer(id, approve))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn broker_decides() {
        let b = Broker::default();
        let (id, rx) = b.open();
        assert!(b.answer(id, true));
        assert_eq!(b.wait(id, &rx, Duration::from_secs(1)), Decision::Approved);
        assert!(!b.answer(id, true), "answered once only");

        let (id, rx) = b.open();
        b.decline_all();
        assert_eq!(b.wait(id, &rx, Duration::from_secs(1)), Decision::Declined);

        let (id, rx) = b.open();
        assert_eq!(b.wait(id, &rx, Duration::from_millis(20)), Decision::TimedOut);
        assert!(!b.answer(id, true), "an expired request cannot be approved later");
    }

    #[test]
    fn prompt_carries_preamble_once_and_the_view() {
        let lib = library::Library::in_memory().unwrap();
        let set = lib.create_playlist(0, "Peak", false, true).unwrap();
        let data = Snapshot::load(&lib).unwrap();
        let view = ViewContext { playlist_id: Some(set), selected_track_ids: vec![4, 9], studio_set_id: Some(set), studio_transition: Some(2) };
        let note = view_note(&view, &data);
        assert!(note.contains("Open: set \"Peak\""));
        assert!(note.contains("Selected track ids: 4, 9"));
        assert!(note.contains("transition 3"));
        assert_eq!(view_note(&ViewContext::default(), &data), "[Stickwise view]\nNothing open.");
        let pre = preamble("cs");
        assert!(pre.contains("Answer in Czech"));
        let first = build_prompt("najdi techno", &note, Some(&pre));
        assert!(first.starts_with("You are the assistant") && first.ends_with("najdi techno"));
        let next = build_prompt("dál", &note, None);
        assert!(next.starts_with("[Stickwise view]") && !next.contains("You are the assistant"));
    }

    #[test]
    fn sessions_have_no_tools_or_user_settings() {
        let o = &claude_meta()["claudeCode"]["options"];
        assert_eq!(o["tools"], json!([]));
        assert_eq!(o["settingSources"], json!([]));
        assert_eq!(o["strictMcpConfig"], true);
    }
}
