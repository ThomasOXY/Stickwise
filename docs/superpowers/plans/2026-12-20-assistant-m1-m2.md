# AI Assistant (Claude over ACP) — M1 + M2 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans. Steps use checkbox (`- [ ]`) syntax.

**Goal:** A chat panel in Stickwise where Claude (on the DJ's Claude Code login, via ACP) finds tracks, analyses and proposes sets, and creates or edits playlists/sets after the DJ confirms — with no access to anything but Stickwise's tools.

**Architecture:** Stickwise is an ACP client: it starts `claude-agent-acp` (installed by the app with npm into its data folder, pointed at the DJ's `claude`) and talks newline-delimited JSON-RPC over stdio from a thread. The agent gets Stickwise's tools as a stdio MCP server: the app's own executable started with `--mcp-bridge <socket> <token>` forwards stdio to a Unix socket served inside the app, where a small MCP handler dispatches to tool functions over the library. Write tools wait for the DJ's confirmation in the chat. All blocking I/O on threads (the app has no async runtime of its own).

**Tech Stack:** Rust (std threads, `std::os::unix::net`, serde_json), Tauri 2 events/commands, Svelte 5; no new crates.

**Spec:** `docs/superpowers/specs/2026-12-20-assistant-chat-design.md` (incl. 6a M0 results). Codex/Gemini: later, after they pass the same check.

## Global Constraints
- Claude session options, always: `_meta.claudeCode.options = { tools: [], settingSources: [], strictMcpConfig: true }`; client capabilities: no `fs`, no `terminal`; `cwd` = empty `<app data>/assistant/workspace`.
- `session/request_permission`: allow only tool calls whose title/name contains `stickwise`; reject everything else and show a grey note.
- Sent to the provider: title, artist, key, BPM, energy, genre, label, rating, duration, id, playlist/set names. Never paths, comments, audio.
- Every write (create/add/remove/reorder) only after the DJ presses the confirm button; 10 min timeout = declined.
- Texts cs/en/de; English tool names/descriptions; commit messages in English.

## Review Focus
- Agent missing or not logged in: the panel says so with what to do; nothing hangs. → Task 5.
- Agent process dies mid-turn: error message, Restart works, socket and bridge cleaned up. → Task 4 test (fake agent exits).
- Huge results (search returning thousands): capped (limit ≤ 200, default 50) with a "more available" count. → Task 2 test.
- Unknown or stale ids from the model (deleted track, wrong playlist): tool error text, no panic, nothing written. → Task 2 test.
- DJ closes the panel or switches set while a confirmation waits: the request resolves as declined. → Task 5.

### Task 1: Library search and energy cache
**Files:** `crates/library/src/peer.rs` (migration 4: `ALTER TABLE tracks ADD COLUMN energy_calc REAL NOT NULL DEFAULT 0;`), `crates/library/src/search.rs` (new), `crates/library/src/lib.rs`, `crates/analysis/src/set_planner.rs` (`pub fn camelot_neighbours(key: &str, relations: &[&str]) -> Vec<String>`; relations `same`, `+1`, `-1`, `relative`, `+2`).
**Produces:** `pub struct TrackFilter { text, bpm_min, bpm_max, keys: Vec<String>, genres, labels, energy_min, energy_max, rating_min, in_playlist: Option<i64>, not_in_playlist: Option<i64>, sort: Sort, limit }`; `Library::search_tracks(&TrackFilter) -> Result<(Vec<Track>, usize /* total */)>` (energy = `energy_tag` if > 0 else `energy_calc` if > 0 else unknown; keys compared on Camelot form); `Library::set_energy_calc(id, f64)`, `Library::tracks_missing_energy_calc() -> Vec<i64>`.
- [ ] Tests: BPM range and Camelot keys (`Am` matches `8A`), genre/label case-insensitive, energy prefers tag, playlist in/out, limit + total, `camelot_neighbours("8A", &["same","+1","-1","relative"]) == ["8A","9A","7A","8B"]`. `cargo test -p library -p analysis`. Commit `feat(library): track search and computed energy cache for the assistant`.

### Task 2: Tool layer
**Files:** `app/src-tauri/src/assistant/mod.rs`, `assistant/tools.rs` (new).
**Produces:** `pub fn tool_list() -> serde_json::Value` (MCP `tools/list` entries for `stickwise_search_tracks`, `stickwise_get_tracks`, `stickwise_camelot_neighbours`, `stickwise_list_playlists`, `stickwise_get_playlist`, `stickwise_analyze_set`, `stickwise_suggest_order`, `stickwise_current_view`, `stickwise_create_playlist`, `stickwise_add_tracks`, `stickwise_remove_tracks`, `stickwise_reorder`); `pub enum ToolOutcome { Done(String), NeedsConfirm(WriteAction), Error(String) }`; `pub fn run_tool(name: &str, args: &Value, ctx: &ToolCtx) -> ToolOutcome` where `ToolCtx { lib: &Library, plan_track: &dyn Fn(&Track) -> PlanTrack, view: &ViewContext }`; `pub enum WriteAction { Create{name, track_ids, as_set, parent}, Add{playlist, track_ids, position}, Remove{playlist, track_ids}, Reorder{playlist, track_ids} }` with `fn apply(&self, lib) -> Result<String>` and `fn preview(&self, lib) -> PreviewDto`.
- [ ] Tests (in-memory library): search output has no `path`/`comment`; limit cap 200 + `more`; unknown ids → `Error`; analyze_set reports key relation, BPM % jump, energy step per pair; write tools return `NeedsConfirm` and write nothing until `apply`. `cargo test -p rbx-app assistant`. Commit `feat(app): Stickwise tools for the assistant`.

### Task 3: MCP over a socket, bridge mode
**Files:** `assistant/mcp.rs` (new), `main.rs` (bridge mode before Tauri).
**Produces:** `pub fn handle(msg: &Value, tools: &dyn Fn(&str, &Value) -> Value) -> Option<Value>` (initialize, notifications/initialized, tools/list, tools/call → `{content:[{type:text,text}], isError}`); `McpServer::start(dir, on_call) -> (socket_path, token)` (Unix socket 0600, one thread per connection, first line must be the token); `fn run_bridge(socket, token) -> !` (stdin→socket, socket→stdout).
- [ ] Tests: `handle` for initialize/tools/list/tools/call/unknown method; server rejects a wrong token; bridge round-trip through a socket pair. Commit `feat(app): MCP server over a socket with a stdio bridge`.

### Task 4: ACP client
**Files:** `assistant/acp.rs` (new).
**Produces:** `AcpClient::start(cmd: Command, events: Sender<AcpEvent>) -> AcpClient` over any `Read`/`Write` pair (`AcpClient::over(reader, writer, events)` for tests); `initialize()`, `new_session(cwd, mcp: McpStdio, meta: Value) -> SessionId`, `prompt(session, text) -> StopReason` (blocking; streams `AcpEvent::{Text(String), Thought(String), ToolCall{id,title,status}, ToolUpdate{id,status}, Notice(String), Quota(Value), Auth(Value)}`), `cancel(session)`; permission policy built in (allow `stickwise`, reject others → `AcpEvent::Rejected(title)`); refuses `fs/*` and `terminal/*` requests with -32601.
- [ ] Tests with a scripted fake agent over pipes: full turn with text + tool call; a permission request for `Read` is rejected and one for `stickwise_ping` allowed; `fs/read_text_file` refused; agent exit mid-prompt → `Err` and no hang. Commit `feat(app): ACP client for the assistant`.

### Task 5: Assistant manager, commands, adapter
**Files:** `assistant/manager.rs` (new), `main.rs` (state, commands), `crates/i18n/locales/app.json`.
**Produces:** commands `assistant_status() -> {claude: {installed, adapter, loggedIn?}}`, `assistant_install()` (npm install of pinned `@agentclientprotocol/claude-agent-acp` into `<app data>/assistant/adapter`, as a job), `assistant_send(text, view: ViewContext)`, `assistant_cancel()`, `assistant_reset()`, `assistant_confirm(id, approve)`; events `assistant:event` (`{kind: text|thought|tool|tool_update|rejected|confirm|status|error|quota|done, …}`). Starts the agent lazily on first send; one session per chat; prepends a hidden preamble on the first prompt and a short view-context block on every prompt; confirmation broker blocks the MCP call until `assistant_confirm` or 10 min.
- [ ] Unit test the preamble/context builder and the broker timeout/decline. Commit `feat(app): run Claude as the assistant over ACP`.

### Task 6: Energy backfill
**Files:** `assistant/manager.rs` or `peer.rs` background loop.
- [ ] On first assistant use, compute `energy_calc` for tracks missing it with `plan_track` (background, in batches), emitting progress as a job. Commit `feat(app): compute track energy for assistant searches`.

### Task 7: Chat panel
**Files:** `app/src/lib/AssistantPanel.svelte`, `app/src/lib/assistant.svelte.ts` (state, events), `App.svelte` (right panel, ⌘J), `LibraryHeader.svelte` + `MixStudio.svelte` (button), `app/src/lib/api.ts`, `app/src/locales/assistant.json` (+ import in `i18n.svelte.ts`).
Behaviour per spec 5.5: messages (Markdown, track ids clickable → select track), tool cards, grey rejected notes, confirm cards with preview list + energy sparkline and Create/Cancel, Stop, New chat, status (install / log in in Terminal / connecting / working / error), quota line.
- [ ] `npm run check`, `npm test`, `npm run build`. Commit `feat(assistant): chat panel`.

### Task 8: Verify
- [ ] `cargo test --workspace --release`, frontend checks; manual: install adapter, ask for "10 tracks for Sandstorm, 8A/9A, 126–130, energy 7+", create a set after confirming, open it in the planner, Stop mid-answer, kill the agent process and restart.
