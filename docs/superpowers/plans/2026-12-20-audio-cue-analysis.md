# Audio-based structure analysis Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Cue points (Mix in, Drop, Breakdown, Build, Outro, Mix out) computed from the decoded audio, bar-exact, merged with CUE-DETR where installed, cached per track, used by Smart Cue, the Set Planner, Set Mix and the assistant — with measured improvement against the DJ's own cues.

**Architecture:** `analyzer::features` turns decoded audio + the beat grid into per-beat band/onset features; `analysis::structure` (pure) segments those into the existing `smart_cue::Suggestion` type and proposes a downbeat shift. The app runs both in a background queue (with CUE-DETR when installed), caches results in `<app data>/structure/<key>.json`, and `library_suggestions` prefers the cache over today's waveform analysis. A CLI `rbx structure-eval` measures every variant against the DJ's hot cues.

**Tech Stack:** Rust 2024 (analyzer: symphonia + existing biquad bands; analysis: pure), Tauri 2 commands/events, Svelte 5, existing Python sidecar (CUE-DETR).

**Spec:** `docs/superpowers/specs/2026-12-20-audio-cue-analysis-design.md`

## Global Constraints

- macOS, Rust; decoding with symphonia (already in `analyzer`); **no new network dependencies**; nothing leaves the Mac.
- Audio files, the DJ's stick and the rekordbox library are **read-only**; never write to the stick without explicit OK.
- Tempo and beat positions are never changed; a DJ-edited grid (`grids` table) is never changed and gets no downbeat suggestion.
- A downbeat shift is **only suggested**; applied only on the DJ's confirmation, stored as a DJ-edited grid (undoable with the existing "reset grid").
- Never overwrite the DJ's own hot cues, edited transitions or edited grid; cues written by "Apply plan" are never rewritten silently.
- Analysis must not block the planner/studio UI and must not cause dropouts: it pauses between tracks while the Set Mix player plays.
- `hot_cue_plan` stays as it is (AI picks when an AI result exists).
- Library tracks only; Smart Cue on stick tracks unchanged.
- Fallback everywhere: no cache → today's waveform result (`smart_cue::analyze`).
- UI strings in cs/en/de (`app/src/locales/*.json`, `crates/i18n/locales/*.json`); commits and release notes in English.
- Success gate (spec 7): baseline = waveform without AI. **A alone** beats waveform on ±1 bar and ±1 beat, ±1 beat by **≥ 10 percentage points**; **A+AI** beats waveform+AI. Tune on even track ids, report on odd track ids.

## Review Focus

1. Missing/undecodable audio (drive not mounted, broken file) → the track is skipped with a job message, falls back to waveform, and is retried next time (not cached as failed forever).
2. The DJ edits a grid while the track is queued/being analysed → the result for the old grid is not used (cache key includes a grid fingerprint).
3. Studio playback during a library-wide analysis → no audio dropouts; analysis waits between tracks while playing.
4. Very short tracks (< 24 bars) or tracks without a grid → no structure file claims anything; fallback to waveform, no panic.
5. Grids with tempo changes (irregular beat spacing) → features stay per beat; no downbeat suggestion when the grid has more than one tempo.

---

### Task 1: Shared pieces in `analysis`

**Files:**
- Create: `crates/analysis/src/structure.rs` (types only in this task)
- Modify: `crates/analysis/src/smart_cue.rs` (extract Mix-out placement; move AI cache key), `crates/analysis/src/lib.rs`, `app/src-tauri/src/sidecar.rs` (use moved key)

**Interfaces:**
- Produces:
  - `pub struct BeatFeatures { pub time_ms: u32, pub beat_number: u16, pub low: f32, pub mid: f32, pub high: f32, pub flux: f32, pub rms: f32 }` in `analysis::structure` (`#[derive(Debug, Clone, Copy, Default, PartialEq)]`).
  - `pub fn place_mix_out(points: &[Suggestion], bar_energy: &[f32], end_bar: usize, on_phrase: &dyn Fn(usize) -> bool) -> Option<usize>` in `smart_cue` — the exact rule of commit `58fa9a4` (0-based bar; Outro wins; calm part after last drop; else 16 bars before end; else 32 before end on phrase), used by `smart_cue::analyze` and later by `structure::analyze`.
  - `pub fn ai_cache_key(source: &str, file_path: &str, size: u64) -> String` in `smart_cue` (the FNV-1a of `Sidecar::key`, unchanged output); `Sidecar::key` calls it.

- [ ] **Step 1:** Test `ai_cache_key_is_stable`: `assert_eq!(ai_cache_key("library", "/a/b.mp3", 123), <value computed by today's Sidecar::key>)` (compute once with the current function, paste the literal).
- [ ] **Step 2:** Run `cargo test -p analysis ai_cache_key` → FAIL (not defined).
- [ ] **Step 3:** Move the key function; extract `place_mix_out` from `analyze` without changing behaviour.
- [ ] **Step 4:** `cargo test -p analysis -p rbx-app --release` → all pass (the three Mix-out tests from `58fa9a4` included).
- [ ] **Step 5:** Commit `refactor(analysis): share mix-out placement and the AI cache key`.

### Task 2: Per-beat features from audio (`analyzer::features`)

**Files:**
- Create: `crates/analyzer/src/features.rs`
- Modify: `crates/analyzer/src/lib.rs` (`pub mod features;`), `crates/analyzer/Cargo.toml` (`analysis.workspace = true`)

**Interfaces:**
- Consumes: `analysis::structure::BeatFeatures`; `bands::frames(samples, rate, fps)`.
- Produces: `pub fn beat_features(samples: &[f32], rate: u32, beats: &[(u32, u16)]) -> Vec<BeatFeatures>` — one entry per grid beat (time_ms, beat_number from the grid), band means over `[beat, next beat)` from `bands::frames` at 200 fps, `flux` = mean positive frame-to-frame rise of mid+high, `rms` = mean `peak`. The last beat uses the median beat length. Empty `beats` → empty vec.

- [ ] **Step 1:** Tests in `features.rs` with a synthetic 44.1 kHz signal at 128 BPM (helper builds 8 bars of 60 Hz sine bursts on every beat = "kick", then 8 bars of 3 kHz noise only):
  - `kick_bars_have_low_energy`: mean `low` of bars 1–8 > 5 × mean `low` of bars 9–16.
  - `noise_bars_have_high_energy`: mean `high` of bars 9–16 > 5 × bars 1–8.
  - `one_entry_per_beat`: `beat_features(..).len() == beats.len()` and times equal the grid's.
  - `empty_grid_gives_nothing`.
- [ ] **Step 2:** `cargo test -p analyzer features` → FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** `cargo test -p analyzer features --release` → PASS.
- [ ] **Step 5:** Commit `feat(analyzer): per-beat band and onset features`.

### Task 3: Structure from features (`analysis::structure`)

**Files:**
- Modify: `crates/analysis/src/structure.rs`

**Interfaces:**
- Consumes: `BeatFeatures`, `smart_cue::{Suggestion, Kind, place_mix_out}`.
- Produces:
  - `pub fn analyze(beats: &[BeatFeatures], bpm: f32) -> Vec<Suggestion>` — bars from downbeats (`beat_number == 1`); per-bar feature vectors; a boundary candidate on **every bar** (novelty from a checkerboard kernel over bar self-similarity + change in low-band presence), 8/16-bar phrases only as a score bonus; labels: Drop (low back after ≥ 1 phrase without, or energy step up with low on), Break (low away ≥ 8 bars), Build (phrase before a drop rising in flux/high without low), Outro (sustained drop at the end), Up/Down otherwise; Mix in at the first downbeat; Mix out via `place_mix_out`. Fewer than 24 bars → only Mix in. Same `Suggestion` fields as `smart_cue::analyze` (`bar` 1-based, `confidence` 0..1, `ai: false`).
  - `pub fn downbeat_shift(beats: &[BeatFeatures]) -> Option<(u8, f32)>` — beats (1..=3) to move bar 1 forward so that the strongest low-band beats and section changes fall on beat 1; `None` when the grid already fits, when confidence < 0.7, or when beat spacing varies by more than 2 % (tempo changes).
- Tests build `BeatFeatures` directly (no audio), 128 BPM:

- [ ] **Step 1:** Tests:
  - `drop_lands_on_its_bar`: low off bars 1–5, on from bar 6 → a `Drop` with `bar == 6` (today's 4-bar grid would say 5 or 9).
  - `break_needs_a_phrase`: low off bars 33–36 only (4 bars) inside a drop → no `Break`; off bars 33–48 → `Break` at 33.
  - `build_before_drop`: flux/high rising bars 25–32, low off, drop at 33 → `Build` at 25.
  - `mix_out_after_last_drop`: same layout as smart_cue test `mix_out_waits_for_the_last_drop_to_end` → `MixOut` bar 69.
  - `short_track_only_mix_in`: 20 bars → exactly one suggestion, `MixIn`.
  - `downbeat_shift_found`: kick/low strongest on beat 2 of every bar and section changes on beat 2 → `Some((1, c))`, `c >= 0.7`.
  - `downbeat_shift_none_when_right` (strongest on beat 1) and `downbeat_shift_none_for_tempo_changes` (beat spacing jumps 5 % halfway) → `None`.
- [ ] **Step 2:** `cargo test -p analysis structure` → FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** `cargo test -p analysis --release` → PASS.
- [ ] **Step 5:** Commit `feat(analysis): bar-exact structure from audio features`.

### Task 4: Measure (`rbx structure-eval`) and tune

**Files:**
- Modify: `cli/src/main.rs` (new subcommand), `cli/Cargo.toml` (`analyzer.workspace = true`)
- Modify: `docs/superpowers/specs/2026-12-20-audio-cue-analysis-design.md` (numbers in section 7)

**Interfaces:**
- Consumes: Tasks 1–3; `library::Library::{open, tracks, cues, grid}`; `analyzer::decode::decode`; ANLZ reading as in `smart_cue_cmd`.
- Produces: `rbx structure-eval <library.sqlite> [--split even|odd|all] [--detr <jsonl>] [--track <id>]`. Ground truth = library cues with `slot > 0 && comment.is_empty()` (the DJ's hot cues; Stickwise-written cues carry labels). Opens a **copy** of the DB (document in `--help`: run on a copy). For each track: variants **W** (`smart_cue::analyze` on ANLZ waveform), **A** (decode → `beat_features` → `structure::analyze`, grid = edited grid else ANLZ grid), **W+AI**, **A+AI** (`with_ai`, threshold `AI_THRESHOLD`, from `--detr` JSON lines of `sidecar/cue_detr.py`). Prints per variant: DJ cues hit ±1 bar, ±1 beat (percent), share of suggestions on a DJ cue, and Mix-out-inside-a-drop count by the variant's own drops. `--track` prints the cue list like `smart-cue` does. `--split even|odd` filters by track id parity.

- [ ] **Step 1:** Run baseline on a copy: `cp ~/Library/Application\ Support/cz.thomasoxy.rbexport/library.sqlite /tmp/sw-eval.sqlite && cargo run -p cli --release -- structure-eval /tmp/sw-eval.sqlite --split even` → prints W and A rows (A from Task 3 defaults).
- [ ] **Step 2:** Produce AI results once for the cued tracks: `uv run --project sidecar sidecar/cue_detr.py <paths of cued tracks> > /tmp/detr.jsonl` (paths from `--list` output or a sqlite query), rerun with `--detr /tmp/detr.jsonl`.
- [ ] **Step 3:** Tune Task 3 thresholds/weights **on `--split even` only** until A beats W on ±1 bar and by ≥ 10 points on ±1 beat; keep Task 3 tests green after each change.
- [ ] **Step 4:** Report once with `--split odd` (all four variants). Write both tables (even/odd, date, commit) into spec section 7. If the gate fails on odd, stop and report to the DJ instead of shipping.
- [ ] **Step 5:** Commit `feat(cli): structure-eval against the DJ's hot cues` (+ tuning commits `tune(analysis): …` as separate commits).

### Task 5: Cache, background queue and use in the app

**Files:**
- Create: `app/src-tauri/src/structure.rs` (cache + queue + commands)
- Modify: `app/src-tauri/src/main.rs` (manage state, register commands), `app/src-tauri/src/library_cmds.rs` (`plan_track` and library Smart Cue use `library_suggestions`), `app/src-tauri/src/mix_cmds.rs` (`pub fn is_playing(app: &AppHandle) -> bool` from `MixState`), `crates/i18n/locales/app.json`

**Interfaces:**
- Consumes: Tasks 1–3; `analyzer::decode::decode`; `library_cmds::{lib, edited_beats}`; `Jobs`, `dto::JobEvent`, `emit_job`.
- Produces:
  - `pub struct StructureFile { pub version: u32, pub key: String, pub suggestions: Vec<SuggestionRecord>, pub downbeat_shift: Option<u8>, pub mismatch: bool }` (serde JSON; `SuggestionRecord` mirrors `Suggestion`), stored as `<app data>/structure/<key>.json`.
  - `pub fn structure_key(t: &library::Track, beats: &[(u32, u16)]) -> String` = hash of path + file size + mtime + `STRUCTURE_VERSION` (const, start at 1) + grid fingerprint (bpm/anchor or first/last beat times).
  - `pub fn cached(app, t) -> Option<StructureFile>` (None when the key differs).
  - `pub(crate) fn library_suggestions(app: &AppHandle, t: &library::Track) -> Option<Vec<Suggestion>>` — cache (merged with AI via `with_ai` when an AI result exists, labels from the cached structure) else today's `suggestions_for`; when the cache is missing it enqueues the track.
  - Command `structure_analyze(track_ids: Vec<i64>, ai: bool) -> Result<u32, String>` (job id; one queue, later calls append; already-current tracks skipped).
  - Event `structure-changed` with `Vec<i64>` (track ids finished in the last batch).
  - `mismatch` = ANLZ grid's last beat more than 8 s from the file's duration.
- Queue rules: one worker thread; per track decode → features → structure → write file → drop samples; `is_playing` → sleep 500 ms and recheck between tracks; decode error → job message, no file written (retried next time); job event `phase: "structure"`, label `app.structure.label`.

- [ ] **Step 1:** Tests in `structure.rs`:
  - `key_changes_with_grid_and_file` (different beats or size/mtime → different key; same inputs → same key).
  - `analyses_a_wav` (write a 30 s synthetic WAV to a tempdir, analyse with a 128 BPM grid → file written, `suggestions[0].kind == MixIn`).
  - `missing_file_writes_nothing` (path that does not exist → error, no cache file).
  - `old_grid_result_is_ignored` (cache written for grid X, `cached` with grid Y → None).
- [ ] **Step 2:** `cargo test -p rbx-app structure` → FAIL.
- [ ] **Step 3:** Implement; switch `plan_track` and the library Smart Cue command to `library_suggestions`.
- [ ] **Step 4:** `cargo test --workspace --release` → PASS.
- [ ] **Step 5:** Commit `feat(app): cached audio structure analysis in the background`.

### Task 6: CUE-DETR in the queue

**Files:**
- Modify: `app/src-tauri/src/structure.rs`

**Interfaces:**
- Consumes: `Sidecar::{installed, run, cached}`, `ai_cache_key`.
- Produces: with `ai: true` and the sidecar installed, the queue runs `Sidecar::run` for queued tracks without an AI cache after their structure is done (same job, its own progress text); without the sidecar the flag is ignored silently. `library_suggestions` merges via `with_ai(input, &cached_structure, &ai, AI_THRESHOLD)`.

- [ ] **Step 1:** Test `merge_takes_labels_from_audio_structure`: a cached structure with `Drop` at bar 33 and an AI candidate 200 ms after that downbeat → merged list has a `Drop` (from the structure) at the bar-33 downbeat, `ai == true`.
- [ ] **Step 2:** FAIL → implement → `cargo test -p rbx-app structure --release` PASS.
- [ ] **Step 3:** Commit `feat(app): CUE-DETR with the audio structure`.

### Task 7: UI — triggers, apply-plan wait, downbeat suggestion, mismatch

**Files:**
- Modify: `app/src/lib/api.ts` (`structureApi.analyze(trackIds, ai)`), `app/src/lib/SetPlanner.svelte`, `app/src/lib/TrackTable.svelte` (context menu), `app/src/lib/PlaylistTree.svelte` (context menu), `app/src/lib/Deck.svelte` or `GridPanel.svelte` (suggestion + mismatch), `app/src/lib/state.svelte.ts` (listen `structure-changed`), `app/src-tauri/src/library_cmds.rs` (`library_track_detail` returns `downbeatShift: Option<u8>` and `analysisMismatch: bool` from the cache), `app/src/locales/library.json`, `app/src/locales/planner.json`

**Interfaces:**
- Consumes: Task 5 command/event; existing `libApi.setGrid(id, bpm, anchorMs)`, `mix.load(set, { regenerate: true })`.
- Behaviour:
  - Opening a set in the planner/studio calls `structureApi.analyze(set.trackIds, true)`.
  - `structure-changed` for tracks of the open set → reload the plan; Set Mix reloads with `regenerate: true` (edited transitions stay).
  - "Apply plan" while the set's tracks are still queued: shows progress with "Skip" (skip = apply with today's result). If analysis finishes after applying, the planner shows "Apply again with the more exact analysis" (button; never automatic).
  - Context menu "Analyse structure" on selected tracks and on a playlist.
  - Deck (library track, grid not edited, `downbeatShift = N`): notice "Bar 1 is probably N beat(s) off — move it?" with Move / Dismiss; Move calls `setGrid(id, bpm, anchorMs + N * 60000 / bpm)`. Same badge on the track row in the planner.
  - `analysisMismatch`: notice "The analysis does not match this file" with "Analyse again" (existing own analysis).
- Strings (cs reference, plus en/de): `library.structure.analyse` "Analyzovat strukturu", `library.structure.shift` "Jednička je asi o {count} dob vedle — posunout?" (plural forms), `library.structure.move` "Posunout", `library.structure.dismiss` "Nechat", `library.structure.mismatch` "Analýza nesedí na tento soubor", `planner.structure.waiting` "Analyzuji tracky setu…", `planner.structure.skip` "Přeskočit", `planner.structure.reapply` "Použít znovu s přesnější analýzou".

- [ ] **Step 1:** `npm run check` and `npm test` pass after the changes.
- [ ] **Step 2:** In the dev app: open set PEAK TIME → structure job runs (Jobs panel), plan reloads when done; context menu action queues tracks; a track with a shifted grid shows the notice and Move updates the grid.
- [ ] **Step 3:** Commit `feat(structure): analyse set tracks, downbeat suggestion, mismatch notice`.

### Task 8: Verify

- [ ] `cargo test --workspace --release`, `cd app && npm run check && npm test && npm run build` all pass.
- [ ] `rbx structure-eval --split odd` table is in the spec and meets the gate.
- [ ] Independent branch review (reviewer profile), fix findings.
- [ ] DJ listens to PEAK TIME and ADRI transitions after "Apply plan"; Mix out never inside a drop.
