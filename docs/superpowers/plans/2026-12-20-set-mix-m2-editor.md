# Set Mix M2 — Transition Editor Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A transition editor in the planner (variant A "DAW timeline" from the prototype): pick a transition on the set strip, see both tracks' waveforms on the beat grid, change technique / length / start, shape the six curves of both decks point by point, play and loop it through the mix engine, with undo — and the engine follow-ups from the M1 review.

**Architecture:** Rust stays the single source of curves and sound: `mix-engine` gains a stored key beat, curve helpers, hold semantics outside transitions, grid-based tempo, a seamless loop region and background deck opening. Tauri commands save one edited transition at a time (marked `edited`) and push the new doc to the running player. The Svelte editor keeps a local copy of the mix, edits it, and saves on gesture end; pure math (beat maps, curve values, snapping, lane scales) lives in a TypeScript module tested with Node's built-in test runner.

**Tech Stack:** Rust 2024 (`crates/mix-engine`, `app/src-tauri`), Svelte 5 runes, TypeScript, Node 26 `node --test` (native type stripping, no new dependencies), existing `waveform.ts` painter.

**Spec:** `docs/superpowers/specs/2026-12-20-set-mix-design.md` (6.1, 6.2, 6.7 incl. the variant A decision). Prototype for look and interaction: branch `prototype/set-mix-editor`, file `app/prototype/set-mix-editor.prototype.html` (`git show prototype/set-mix-editor:app/prototype/set-mix-editor.prototype.html > /tmp/p.html`).

## Global Constraints

- Positions in beats; curve points are beats relative to the transition start, in the outgoing track's beats (spec 6.1).
- Tempo rule unchanged: A is master; B holds the set tempo up to 8.0 BPM difference, above plays native (spec 6.2).
- Any change the DJ makes in the editor saves the transition with `edited = true`; the planner never overwrites it (spec 6.1). "Reset to technique" regenerates the curves only; the transition stays `edited`.
- Snap: curve points to a beat (Shift = ¼ beat); transition start to a bar (Shift = 16-bar phrase) (spec 6.7).
- Point editing: drag; double-click empty space adds; double-click a point cycles shape `linear → hold → smooth`; Alt-click removes (spec 6.7).
- Lengths offered: 8 / 16 / 32 / 64 bars (a hard cut is the Echo out technique, not a length; the prototype's "cut" button is dropped).
- EQ lanes show −26 … +6 dB, anything at or below −26 dB displayed and stored as kill (`KILL_DB = -60.0` in the engine).
- Keys while the editor is open: Space play/pause, L loop, ⌘Z undo, ⇧⌘Z redo; ignored while typing in an input.
- Save continuously (no Save button); every DJ-visible text through i18n cs/en/de, Czech is the reference.
- MIT-compatible dependencies only; no new npm or cargo dependencies in this plan.

## Review Focus

- Editing while the set plays: the player keeps its position and plays the new curves from there, no stale audio, no second player. → test in Task 4 (renderer `set_doc` + seek keeps position) and manual check in Task 13.
- Dragging a start into the previous transition or past the end of track A: `validate` clips it, the editor shows the clipped value and the issue, nothing breaks. → test in Task 6 (`mix_save_transition` returns the clipped doc).
- A track without a beat grid in the editor: waveform and curves use the 120 BPM fallback map, a warning is shown, editing works. → test in Task 7 (`beatMap` fallback).
- Undo after switching to another transition restores the transition it belongs to and saves that one. → test in Task 8 (`History` keeps the index).
- Loop region reaching past the end of the set: clamped to the set length; playing the last transition loops without hanging. → test in Task 4.

---

## Engine

### Task 1: Key beat, technique ids, curves helper

**Files:**
- Modify: `crates/mix-engine/src/doc.rs` (`MixTransition.key_beat`), `crates/mix-engine/src/technique.rs`

**Interfaces:**
- Produces:
  - `MixTransition.key_beat: Option<f64>` (`#[serde(default)]`; beats from the start where the trick lands; set by `from_plan`).
  - `pub fn technique_from_id(id: &str) -> Option<Technique>` (inverse of `Technique::id`).
  - `pub fn reset_curves(t: &mut MixTransition)` — curves from `technique_from_id(&t.technique)` (unknown → `LongBlend`), `t.bars`, `t.key_beat`; leaves start, cue-in, tempo and `edited` untouched.

- [ ] **Step 1: Failing tests** in `technique.rs`: `technique_from_id` round-trips all five ids and returns `None` for `"x"`; `from_plan(DropSwap …)` stores `key_beat == Some(32.0)` (existing fixture); `reset_curves` on a transition with hand-moved points and `bars = 8`, technique `long-blend` gives `length_beats() == 32.0` and keeps `start_at_beat` and `edited == true`; an old JSON body without `keyBeat` deserializes with `key_beat == None`.
- [ ] **Step 2: Run** `cargo test -p mix-engine technique` → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** `feat(mix-engine): keep the key beat and regenerate curves from a technique`

### Task 2: Curves before and after a transition

**Files:**
- Modify: `crates/mix-engine/src/render.rs` (`deck_state`), `crates/mix-engine/src/timeline.rs` (transition windows)

Rule (spec 6.7 editing needs it; M1 review item): a deck's **outgoing** curves apply from `min(0, first point beat of any lane of `a`)` before the transition start; its **incoming** curves keep their **last value** after the incoming transition ends, until the outgoing curves take over. With the built-in techniques nothing changes audibly (they end neutral).

**Interfaces:**
- Produces: `Timeline.transitions` unchanged (start/end of the hand-over); `Renderer::deck_state(&self, segment: usize, t: f64) -> DeckState` follows the rule above.

- [ ] **Step 1: Failing tests** in `render.rs`: (a) transition with `a.echo = [(-4, 1, Hold)]`: `deck_state` of A two beats before the transition start has `echo == 1.0`; (b) transition 0 with `b.low` ending at `(64, -6)`: B's `deck_state` 30 s after that transition ends has `low == -6.0`, and once transition 1 starts the `a` curves of transition 1 apply.
- [ ] **Step 2: Run** `cargo test -p mix-engine render` → FAIL.
- [ ] **Step 3: Implement** (compute each transition's earliest curve beat once in `Renderer::set_doc`/`new`).
- [ ] **Step 4: Run** → PASS (all existing render tests still pass).
- [ ] **Step 5: Commit** `feat(mix-engine): curves reach before a transition and hold after it`

### Task 3: Tempo from the grid

**Files:**
- Modify: `crates/mix-engine/src/timeline.rs`

**Interfaces:**
- `Timeline::build`: B's ratio under Hold = `set_bpm / maps[k+1].bpm_at(cue_in_beat)`; the set tempo carried on = A's playing tempo at the start, `maps[k].bpm_at(start_at_beat) * ratio_A`; Native sets `set_bpm = maps[k+1].bpm_at(cue_in_beat)`. Tracks without a grid keep ratio 1.

- [ ] **Step 1: Failing test** `dynamic_grid_ratio`: A steady 128; B's grid runs at 124 for 64 beats then 126; transition with `cue_in_beat = 80` → B ratio = 128/126; existing timeline tests unchanged.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** `cargo test -p mix-engine` → PASS.
- [ ] **Step 5: Commit** `fix(mix-engine): match tempo by the grid at the transition`

### Task 4: Seamless loop region

**Files:**
- Modify: `crates/mix-engine/src/render.rs`, `crates/mix-engine/src/player.rs`

**Interfaces:**
- `Renderer::set_loop(&mut self, region: Option<(f64, f64)>)` — set seconds, clamped to `[0, total]`; when rendering reaches the end it continues from the start internally (warm seek, no flush), so the ring keeps flowing.
- `Renderer::loop_jumps(&mut self) -> Vec<(u64, f64)>` — drains (rendered frame since last seek, jump-to seconds) records.
- `Player::set_loop(&self, region: Option<(f64, f64)>)`; `Pump::position()` maps played frames through the recorded jumps so `Position` events follow the loop.
- `Renderer::set_doc` keeps the loop region.

- [ ] **Step 1: Failing tests:** renderer with loop (5.0, 7.0) seeked to 5.0: rendering 5 s yields audio equal to rendering 5.0–7.0 then 5.0–… (compare the 2nd pass's first 0.5 s to the first pass's, RMS diff < −40 dB); loop (25.0, 99.0) on a 28 s set is clamped to (25.0, 28.0) and rendering never returns 0; pump test: after 3 s of play with loop (5, 7) the reported position is within [5, 7]; `set_doc` then seek keeps position (Review Focus: editing while playing).
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** `feat(mix-engine): seamless loop region for previews`

### Task 5: Open decks off the render thread

**Files:**
- Modify: `crates/mix-engine/src/render.rs`

**Interfaces:**
- `Renderer::set_background_open(&mut self, on: bool)`; when on, decks due within `OPEN_AHEAD_SECS` are opened (file open + `Deck::seek` to the segment start) on a helper thread and handed back over a channel; a deck not ready when its segment starts plays silence until it is (counted in `Renderer::late_opens`). Off (default) keeps today's synchronous behaviour (export and tests stay deterministic). `Player::start` turns it on.

- [ ] **Step 1: Failing tests:** with background open on, the `plays_the_set_through_the_transition` fixture renders the same as with it off (RMS diff < −50 dB) when rendering at real-time pace (sleep between blocks so the helper finishes); `late_opens == 0`.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** `perf(mix-engine): open decks ahead on a helper thread while playing`

## App commands

### Task 6: Save, curves helper, loop, durations

**Files:**
- Modify: `app/src-tauri/src/mix_cmds.rs`, `app/src-tauri/src/main.rs`, `crates/i18n/locales/app.json`

**Interfaces:**
- `TimelineDto` gains `set_bpm: Vec<f64>`; `MixLoadDto.doc` already carries `beats` per track (frontend type extended in Task 7).
- `mix_save_transition(set_id: i64, index: usize, transition: MixTransition) -> MixLoadDto` — stores the pair (`doc.tracks[index].id → [index+1].id`) with `transition.edited`, rebuilds the doc, runs `validate`, returns it, and updates a running player of that set (`Playing.doc != doc` check as in `mix_load`).
- `mix_curves_for(technique: String, bars: u32, key_beat: Option<f64>) -> (DeckCurves, DeckCurves)` — wraps `curves_for`.
- `mix_loop(start: Option<f64>, end: Option<f64>)` — `Player::set_loop` on the running player.
- Durations: `measure_levels` also stores the exact length `dur:<id>:<mtime>` (seconds from `Source::frames`); `build` prefers it over the library `duration`.

- [ ] **Step 1: Failing tests** (Tauri-free, in `mix_cmds.rs` tests on `assemble` + a new pure `apply_edit(doc: &MixDoc, index: usize, t: MixTransition) -> (MixDoc, Vec<Issue>)`): an edit that starts transition 1 inside transition 0 comes back clipped with `Issue::Overlap` (Review Focus); an edit with `edited = true` survives a following `assemble(…, regenerate = true)`.
- [ ] **Step 2: Run** `cargo test -p rbx-app mix_cmds` → FAIL.
- [ ] **Step 3: Implement** commands (heavy work in `blocking`), register them, add i18n error `app.mix.badIndex` (cs/en/de).
- [ ] **Step 4: Run** → PASS; `cargo test -p i18n` → PASS.
- [ ] **Step 5: Commit** `feat(app): save edited transitions, loop previews, exact track lengths`

## Frontend

### Task 7: Mix math in TypeScript

**Files:**
- Create: `app/src/lib/mixMath.ts`, `app/src/lib/mixMath.test.ts`
- Modify: `app/package.json` (`"test": "node --test src/lib/*.test.ts"`), `app/src/lib/api.ts` (types: `MixTrack.beats: [number, number][]`, `MixPoint`, `MixCurve`, `DeckCurves`, `MixTransitionDoc` with `a`, `b`, `keyBeat`, `MixTimeline.setBpm`; wrappers `mix.saveTransition`, `mix.curvesFor`, `mix.loop`)

**Interfaces (all exported from `mixMath.ts`, mirroring `crates/mix-engine`):**
- `KILL_DB = -60`, `LANE_FLOOR_DB = -26`, `LANES: { id: Lane; min: number; max: number; def: number }[]` for `volume 0..1 (1)`, `low|mid|high -26..6 (0)`, `filter -1..1 (0)`, `echo 0..1 (0)`.
- `beatMap(track: MixTrack): BeatMap` with `msAt(beat)`, `beatAt(ms)` (same rules as `BeatMap`, fallback `constant(bpm || 120)`).
- `valueAt(points: MixPoint[], beat: number, def: number): number`; `lengthBeats(t: MixTransitionDoc): number`.
- `snapBeat(beat: number, fine: boolean): number` (1 or ¼); `snapBar(bar: number, phrase: boolean): number` (1 or 16).
- `toY(lane: Lane, v: number): number` (0..1, kill at 0) and `fromY(lane: Lane, y: number): number` (≤ floor → `KILL_DB`).
- `nextShape(s: Shape): Shape` (`linear → hold → smooth → linear`).

- [ ] **Step 1: Failing tests** in `mixMath.test.ts` (same numbers as the Rust tests): constant 120 BPM anchor 500 → `msAt(4) === 2500`, `beatAt(2500) === 4`; fallback map for a track with no beats is 120 BPM (Review Focus); `valueAt` linear/hold/smooth at 0, 2, 4 for points (0,0)→(4,1); `lengthBeats` of a long blend 32 bars = 128; `snapBeat(2.6,false) === 3`, `snapBeat(2.6,true) === 2.5`, `snapBar(23,true) === 16`; `fromY("low", 0) === -60`, `toY("low", 0) ≈ 26/32`; `nextShape("smooth") === "linear"`.
- [ ] **Step 2: Run** `npm test` (in `app/`) → FAIL.
- [ ] **Step 3: Implement** (erasable TypeScript only — no enums/namespaces — so Node can strip types).
- [ ] **Step 4: Run** `npm test` and `npm run check` → PASS.
- [ ] **Step 5: Commit** `feat(planner): mix math for the editor, tested with node --test`

### Task 8: Editor state

**Files:**
- Create: `app/src/lib/mixEditor.svelte.ts`

**Interfaces:**
- `class MixEditor` (one per open planner) with runes state: `data: MixLoad | null`, `sel: number`, `lane: Lane`, `zoom: number (1..8)`, `position: number`, `playing: boolean`, `loop: boolean`, `beat: number` (derived: position relative to the selected transition start, in beats of the set tempo at that track: `(position - timeline.transitions[sel][0]) * setBpm[sel] / 60`).
- `load(setId: number, opts?)`, `select(k: number)`, `edit(fn: (t: MixTransitionDoc) => void, opts?: { save?: boolean })` (clones the selected transition, applies, marks `edited = true`, pushes history, and when `save` (default) calls `mix.saveTransition` and replaces `data` with the returned doc), `commit()` (save after a drag), `undo()`, `redo()`, `resetToTechnique()`, `setTechnique(id: string)`, `setBars(n: number)` (both via `mix.curvesFor`, then `edit`), `play()`, `pause()`, `toggleLoop()` (sets `mix.loop` to `[start − 8 bars, end + 8 bars]` of the selected transition, clamped), `seek(secs)`, `dispose()`.
- `class History` (exported for tests, in `mixMath.ts`): `push(index: number, before: MixTransitionDoc)`, `undo(current: (i: number) => MixTransitionDoc): { index: number; t: MixTransitionDoc } | null`, `redo(…)`; capacity 100.
- Events handled: `mix:position` (with the M1 stale-position guard), `mix:ended`, `mix:levels`, `mix:error`.

- [ ] **Step 1: Failing test** in `mixMath.test.ts`: `History` — edit transition 2, switch to 5, edit it, `undo()` returns index 5 then index 2 with the right bodies; `redo()` replays 2 (Review Focus).
- [ ] **Step 2: Run** `npm test` → FAIL. **Step 3: Implement** `History` and `MixEditor`. **Step 4: Run** `npm test`, `npm run check` → PASS.
- [ ] **Step 5: Commit** `feat(planner): editor state with undo and live saving`

### Task 9: Set timeline

**Files:**
- Modify: `app/src/lib/MixStrip.svelte` (props add `sel: number`, `edited: boolean[]`, `warn: boolean[]`, `zoom: number`, `onselect: (k: number, secs: number) => void`)

Behaviour (prototype variant A): tracks on two rows; transitions shaded, selected outlined in accent, edited with a dot, native-tempo (over 8 BPM) in warning colour; zoom widens the inner strip and keeps the play head in view; click selects the transition at or before the clicked time and seeks there.

- [ ] **Step 1:** Implement; `npm run check` → PASS.
- [ ] **Step 2: Commit** `feat(planner): set strip with selection, edits and zoom`

### Task 10: Waveforms of the transition

**Files:**
- Create: `app/src/lib/TransitionWaves.svelte`

**Interfaces:** props `{ a: MixTrack; b: MixTrack; t: MixTransitionDoc; x0: number; x1: number; detailA: Waveform | null; detailB: Waveform | null; beat: number; onstart: (startAtBeat: number, done: boolean) => void }`.

Behaviour: two canvases (A above B, 62 px each) painted with `waveform.paint(canvas, w, 150, t0, t1)` where `t0/t1` come from `beatMap(a).msAt(t.startAtBeat + x0/x1)` (B: `cueInBeat + x0/x1`); bar lines with every 16th bar stronger; a dark overlay where that deck's volume curve is low (`1 − volume` alpha); play head line at `beat`; dragging A horizontally calls `onstart` with `snapBar` (Shift = phrase) converted to beats, `done` on pointer-up. Details come from `library.trackDetail(id)` (three-band preferred), cached per track id in `MixEditor`.

- [ ] **Step 1:** Implement; `npm run check` → PASS.
- [ ] **Step 2: Commit** `feat(planner): both tracks' waveforms on the beat grid`

### Task 11: Curve lanes

**Files:**
- Create: `app/src/lib/CurveLane.svelte`, `app/src/lib/LaneMinis.svelte`

**Interfaces:**
- `CurveLane` props `{ t: MixTransitionDoc; deck: "a" | "b"; lane: Lane; x0: number; x1: number; beat: number; height?: number; onchange: (points: MixPoint[], done: boolean) => void }` — SVG; draws the other deck's curve faint behind; grid lines every bar (phrase stronger); points per Global Constraints; tooltip with lane, deck, beat, value (`−∞ / kill`, dB, %, LP/HP).
- `LaneMinis` props `{ t; x0; x1; lane: Lane; onpick: (lane: Lane) => void }` — six small read-only previews (both decks), the active one outlined.

- [ ] **Step 1:** Implement; `npm run check` → PASS.
- [ ] **Step 2: Commit** `feat(planner): editable curve lanes for both decks`

### Task 12: Editor layout, inspector, keys, Plan/Mix switch

**Files:**
- Create: `app/src/lib/MixEditor.svelte`, `app/src/lib/MixInspector.svelte`
- Modify: `app/src/lib/SetPlanner.svelte` (segmented **Plan | Mix** at the top; Mix = full-width editor, settings aside hidden; choice kept in `prefs.value.planner.view: "plan" | "mix"`), `app/src/lib/prefs.svelte.ts` (default `"plan"`), `app/src/App.svelte` (global Space leaves the planner alone: `if (e.code === "Space" && app.view !== "planner")`), `app/src/locales/planner.json` (cs/en/de, keys under `planner.editor.*`)

Layout = prototype variant A: strip + zoom on top; left the header (`Transition N / M · A title (key) → B title (key)`, "edited" badge), `TransitionWaves`, lane switcher, two `CurveLane`s (A, B), `LaneMinis`; right `MixInspector`: technique (5 options), length (8/16/32/64), tempo line (`B {b} → {a} BPM ({pct} %) · key lock` or the over-8-BPM warning), start (A bar, B bar, drag hint), "Now" table (six lanes × A/B from `valueAt` at `beat`), transport (Play transition / Pause, Loop, Reset to technique, Undo), "On the stick" (Mix out → B at A bar, Bass swap at the bar where B's low first rises above kill, Mix in at B bar, pitch %). Issues from the last load/save shown under the header with track names. Keys per Global Constraints, attached while the Mix view is mounted.

- [ ] **Step 1:** Add i18n keys; `npm run check` → PASS (typed keys).
- [ ] **Step 2:** Implement; `npm run check`, `npm test`, `npm run build` → PASS.
- [ ] **Step 3: Commit** `feat(planner): transition editor (DAW timeline)`

### Task 13: Verify in the app

- [ ] **Step 1:** `cargo test --workspace --release` and `npm test` / `npm run check` in `app/` → all pass.
- [ ] **Step 2: Manual (real app, `npm run tauri dev -- --release`):** on a real set: select transitions on the strip; change technique and length (curves and waveform dimming follow); drag A's start by bars and by a phrase; move, add, reshape and delete points on two lanes of both decks; play and loop a transition and edit while it loops (sound follows within a moment, position kept); undo/redo across two transitions; reopen the planner — edits are still there and marked; re-plan + apply — edited transitions are kept.
- [ ] **Step 3: Commit** any fixes; note results in the plan's Done section.

## Done when

- All tests pass; the editor works end to end on a real set as in Task 13.
- No item from "Follow-ups for the M2 plan" in the M0/M1 plan is left open except the documented test seam for `build()` with a missing file.

---

## Status (2026-12-20)

Tasks 1–12 done; branch review fixed (4 high, 6 medium, several low). Automated: `cargo test --workspace --release` and `npm test` / `npm run check` / `npm run build` pass. Task 13 manual check in the app: pending with the user.

Open from the review (low, for M3/M4 planning):
- The editor's beat and the loop/preview pads use the set tempo of the track (`setBpm[sel]`), not the grid tempo at the transition; on dynamic grids the play head can sit slightly off the grid. Validation's stretch warning and the 8-BPM rule still use tagged BPM while the timeline uses the grid.
- A loop jump re-opens the playing deck in line on the pump thread (1.25 s of ring); a slow disk could drop out at each jump.
- Undo pressed in the middle of a drag is overwritten by the drag's next move.
- One early A point switches every lane from B's held values to A's curves at that point (by design for now).
