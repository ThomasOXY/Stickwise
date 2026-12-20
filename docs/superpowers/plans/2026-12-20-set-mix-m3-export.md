# Set Mix M3 — Mix Export Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans. Steps use checkbox (`- [ ]`) syntax.

**Goal:** Export a set's mix to WAV (44.1 kHz / 24-bit) or M4A (AAC 256 kb/s) with a `.txt` and `.cue` tracklist, sounding exactly like the studio (spec 6.4).

**Architecture:** `mix-engine::export` renders with the same `Renderer` (in-line deck opening) into a `.partial` WAV via `hound` and renames it at the end; M4A is made from that WAV by macOS `afconvert`. A Tauri job reports progress and can be cancelled. The studio gets an Export button with a small sheet (format, range) and a save dialog, and shows the job's progress itself (the app sidebar with the jobs panel is hidden in the studio).

**Spec:** `docs/superpowers/specs/2026-12-20-set-mix-design.md` 6.4.

## Global Constraints
- Same renderer as playback (no separate DSP); background deck opening off.
- WAV 44 100 Hz, 24-bit PCM, stereo; M4A AAC 256 kb/s via `/usr/bin/afconvert` (no new codec dependencies).
- Never leave a half-written file under the final name: write `<name>.partial`, rename when complete; cancelling deletes partials.
- Tracklist times relative to the exported range; `.cue` INDEX in mm:ss:ff (75 frames/s), references the audio file name.
- Texts cs/en/de.

## Review Focus
- Cancel mid-render: no final file, no partial left. → test in Task 1.
- Range past the end / range inside one track: clamped; tracklist lists only tracks heard in it, first at 00:00. → test in Task 1.
- Destination already exists: replaced only when the export finished. → Task 2 (rename at end).
- Missing audio file in the set: export still runs (silence + listed in the job message). → Task 2.
- 2 h set: runs faster than real time and does not hold the whole mix in memory (streamed). → Task 1 design (chunked writes).

### Task 1: Engine export and tracklist
**Files:** `crates/mix-engine/src/export.rs` (new), `crates/mix-engine/src/lib.rs`, `crates/mix-engine/src/doc.rs` (`MixTrack.artist: String`, serde default), `crates/mix-engine/Cargo.toml` (`hound` to dependencies).
**Produces:** `EngineError::Stopped`; `pub fn export_wav(doc: MixDoc, range: Option<(f64, f64)>, out: &Path, progress: impl FnMut(f64) -> bool) -> Result<ExportReport, EngineError>` (`ExportReport { secs: f64, failed: Vec<(usize, String)> }`; `progress(fraction)` returning false stops); `pub fn tracklist(doc: &MixDoc, timeline: &Timeline, range: Option<(f64, f64)>) -> Vec<Cue>` (`Cue { secs: f64, artist: String, title: String }`); `pub fn tracklist_txt(&[Cue]) -> String` (`"00:00  Artist – Title"` lines); `pub fn tracklist_cue(&[Cue], audio_file: &str, title: &str) -> String`.
- [ ] Tests: export of the two-tone fixture → 24-bit 44.1 kHz stereo WAV of the set length (±1 block), no `.partial` left; stopping at 50 % → no file and no partial; range (10, 15) → 5 s file; tracklist for whole set = [0, 8] s, for range (12, 26) = [B at 0]; cue text has `INDEX 01 00:00:00` and `TRACK 02` with `00:08:00`.
- [ ] `cargo test -p mix-engine` passes. Commit `feat(mix-engine): render a set to a WAV file with its tracklist`.

### Task 2: Export job
**Files:** `app/src-tauri/src/mix_cmds.rs`, `main.rs`, `crates/i18n/locales/app.json`.
**Produces:** command `mix_export(set_id: i64, path: String, format: String /* wav | m4a */, range: Option<(f64, f64)>) -> u32` (job id); job events label `app.mix.exportLabel`, `fraction` while rendering (0–0.9 for M4A, 0.9–1 converting), `dest` = final path; writes `<path>.txt` and `<path>.cue` next to the audio; cancel via existing `cancel_job`.
- [ ] Rust unit test for the file naming helper (`export_paths(path, format) -> (audio, partial, txt, cue)`), `cargo test -p rbx-app mix_cmds` passes. Commit `feat(app): export a set's mix as a job`.

### Task 3: Export in the studio
**Files:** `app/src/lib/MixStudio.svelte` (Export button + sheet: format WAV/M4A, range Whole set / Selected transition (±8 bars) / Visible part; save dialog default `<set>.wav|.m4a` in Music; progress chip with cancel and "Show in Finder" when done), `app/src/lib/api.ts` (`mix.export`), `app/src/locales/planner.json`.
- [ ] `npm run check`, `npm run build` pass; manual export of a real set to WAV and M4A plays in Music/QuickTime and the cue loads. Commit `feat(planner): export the mix from the studio`.

---

## Status (2026-12-20)

Tasks 1–3 done. Engine tests (export, stop, range, tracklist, CUE) and app tests pass; `afconvert` checked by hand: without `-s 0` the AAC came out at ~47 kb/s, with it 256 kb/s. Manual export of a real set: pending with the user.
