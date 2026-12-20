# Set Mix Studio Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace the per-transition editor with a full-screen studio: one continuous, freely navigable timeline of the whole set with in-place curve editing and a single compact toolbar (spec 6.7 "Studio").

**Architecture:** Studio mode is an app-level flag that hides the app chrome and toggles native fullscreen. `MixArrangement.svelte` draws both deck rows on one canvas from a viewport (`start` seconds, `pxPerSec`) using a new region painter in `waveform.ts`; selected-transition curves reuse `CurveLane` in an overlay mode positioned over the rows. Pure viewport math lives in `studioMath.ts` with `node --test` tests. The editor state class `MixEditor` stays.

**Tech Stack:** Svelte 5, TypeScript, Tauri 2 window API (`setFullscreen`), existing `mix-engine` commands.

**Spec:** `docs/superpowers/specs/2026-12-20-set-mix-design.md` 6.7 (Studio bullet). Builds on M2 (`docs/superpowers/plans/2026-12-20-set-mix-m2-editor.md`).

## Global Constraints

- Everything DJ-visible through i18n cs/en/de; Czech reference.
- Editing rules unchanged from M2: points snap to a beat (Shift ¼), start to a bar (Shift 16-bar phrase), double-click adds / cycles shape, Alt-click removes, any DJ change marks `edited`.
- Navigation: wheel/trackpad pans horizontally (both axes); pinch (`ctrlKey` wheel) or ⌘+wheel zooms around the cursor; dragging empty space pans; `+`/`−` zoom, `0` fit set; zoom between whole set and 20 px per beat.
- Studio exit (✕, Esc, Plan) restores fullscreen state and chrome exactly as before entering.
- No new dependencies.

## Review Focus

- Entering the studio while already in macOS fullscreen: leaving it keeps fullscreen. → Task 3 logic (`wasFullscreen`).
- Zooming at the set's start/end: the viewport never scrolls before 0 or past the end. → test in Task 2.
- A track with no waveform (no analysis): its block is drawn as a plain bar, nothing breaks. → Task 4.
- Dragging the first track (no incoming transition): it does not move. → Task 4.
- Playing while zoomed in: the view follows the play head without jumping on every frame. → Task 2 test (`follow`).

---

### Task 1: Segment mapping and fullscreen permission
**Files:** `app/src-tauri/src/mix_cmds.rs` (`SegmentDto` + `track_start: f64`, `ratio: f64`), `app/src-tauri/capabilities/default.json` (`core:window:allow-set-fullscreen`, `core:window:allow-is-fullscreen`), `app/src/lib/api.ts` (`MixSegment.trackStart`, `ratio`).
- [ ] Add fields; `cargo test -p rbx-app mix_cmds` passes; `npm run check` passes. Commit `feat(app): segment track mapping for the studio`.

### Task 2: Viewport math
**Files:** create `app/src/lib/studioMath.ts`, `app/src/lib/studioMath.test.ts`.
**Produces:** `interface View { start: number; pxPerSec: number }`; `toX(v, secs)`, `toSecs(v, x)`; `clampView(v, width, total): View` (start in `[0, max(0, total - width/pxPerSec)]`, pxPerSec in `[width/total, 20 * beatsPerSec]` given `maxPxPerSec`); `zoomAt(v, x, factor, width, total, maxPxPerSec): View` (keeps the time under `x` fixed); `fit(width, total): View`; `follow(v, head, width): View` (moves only when the head leaves the middle 20–80 % band, then puts it at 25 %); `trackTime(seg, secs)`; `rowOf(track) = track % 2`.
- [ ] Tests: `toSecs(toX(v, 12.3)) ≈ 12.3`; zoom ×2 at x=300 keeps `toSecs(v,300)`; clamp at start/end; fit shows exactly the set; follow leaves view unchanged when head at 50 %, moves to 25 % when head at 90 %. `npm test` passes. Commit `feat(planner): viewport math for the studio`.

### Task 3: Studio mode and fullscreen
**Files:** `app/src/lib/state.svelte.ts` (`studio = $state(false)`), `app/src/App.svelte` (hide `Rail`, `Sidebar`, headers and `Deck` when `app.studio`; Esc while studio → exit), `app/src/lib/studio.ts` (`enterStudio()`: remember `isFullscreen()`, set studio, `setFullscreen(true)`; `exitStudio()`: restore, clear studio).
- [ ] `npm run check` passes. Commit `feat(planner): full-screen studio mode`.

### Task 4: Arrangement view
**Files:** `app/src/lib/waveform.ts` (export `paintRegion(px: Uint32Array, W: number, w: Waveform, rate: number, t0: number, t1: number, xa: number, xb: number, y0: number, h: number, shade?: (x: number) => number)`), create `app/src/lib/MixArrangement.svelte`.
Behaviour: ruler (time + bar ticks of the set tempo) 22 px; rows A/B 96 px each; track blocks with title chip, waveform via `paintRegion` (plain bar without waveform), dimmed by the deck's volume curve inside the selected transition; transition overlaps tinted, selected outlined; play head; navigation per Global Constraints; click on a block/overlap selects (overlap → that transition; block → its incoming transition if the click is in its first half and it has one, else outgoing); click on the ruler seeks; dragging a block other than the first shifts its incoming transition's `startAtBeat` by the dragged beats (snap bar / phrase), via the same `edit(…, {record, save})` gesture protocol as M2; double-click empty area seeks and plays.
- [ ] `npm run check` passes. Commit `feat(planner): continuous arrangement of the whole set`.

### Task 5: Curves in place
**Files:** `app/src/lib/CurveLane.svelte` (prop `overlay?: boolean`: transparent background, no bar lines, own height), `app/src/lib/MixArrangement.svelte` (two `CurveLane`s for the selected transition positioned over the A row and B row spanning beats `[x0, x1]` of `ed.window`, using `toX`).
- [ ] `npm run check` passes. Commit `feat(planner): edit curves on the tracks`.

### Task 6: Toolbar, overview, readout
**Files:** create `app/src/lib/StudioBar.svelte` (one row per spec), `app/src/lib/MixStudio.svelte` (bar + overview `MixStrip` with viewport box + arrangement + knob readout at the play head + keys: Space toggle from head, L loop, ⌘Z/⇧⌘Z, `+`/`−`/`0`, ←/→ previous/next transition, Esc exit), `app/src/lib/MixStrip.svelte` (prop `viewport?: [number, number]` drawn as a box).
- [ ] `npm run check`, `npm test`, `npm run build` pass. Commit `feat(planner): studio toolbar and overview`.

### Task 7: Wire in, clean up
**Files:** `app/src/lib/SetPlanner.svelte` (Mix → `enterStudio()` + `MixStudio`; Plan/✕ → `exitStudio()`), delete `MixEditorView.svelte`, `MixInspector.svelte`, `TransitionWaves.svelte`, `LaneMinis.svelte`; i18n keys under `planner.studio.*` (cs/en/de).
- [ ] All checks pass; manual run in the app (navigate, zoom, select, edit points, drag a track, play, loop, exit restores the window). Commit `feat(planner): Mix opens the studio`.

---

## Status (2026-12-20)

Tasks 1–7 done (StudioBar folded into `MixStudio.svelte`). `npm test` (14), `npm run check`, `npm run build`, `cargo test -p rbx-app mix_cmds` pass. Manual check in the app: pending with the user.
