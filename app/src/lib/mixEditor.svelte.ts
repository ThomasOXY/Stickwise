// State of a set's mix in the planner: the loaded mix, playback through the
// mix engine, the selected transition and its edits with undo. One instance
// per open planner, shared by the Plan and Mix views.

import { listen } from "@tauri-apps/api/event";
import { libApi, mix, type MixLoad, type Waveform } from "./api";
import type { Style } from "./waveform";
import { t } from "./i18n.svelte";
import { playhead } from "./studioMath";
import { History, applyRamp, lengthBeats, type Lane, type MixTransitionDoc } from "./mixMath";
import { app } from "./state.svelte";

/** Beats shown (and previewed) before and after a transition. */
export const PAD_BEATS = 32;

export class MixEditor {
  data = $state<MixLoad | null>(null);
  busy = $state(false);
  setId = $state<number | null>(null);
  /** Selected transition (index in the mix). */
  sel = $state(0);
  lane = $state<Lane>("low");
  /** Set seconds being heard. */
  position = $state(0);
  playing = $state(false);
  looping = $state(false);
  /** Scrolling waveforms per track id, one per style (null = none available). */
  // Raw, not deep state: a waveform is read a million times per paint, and
  // through Svelte's proxy every read is tracked (50× slower in WebKit).
  details = $state.raw<Record<number, Waveform[] | null>>({});
  /** Waveform style, shared with the deck. */
  waveStyle = $state<Style>((localStorage.getItem("wave-style") as Style) || "three-band");
  /** Height of a deck row in the studio (px). */
  rowHeight = $state(Number(localStorage.getItem("studio-row")) || 72);
  canUndo = $state(false);
  canRedo = $state(false);

  private history = new History();
  /** After a seek, positions from before it may still arrive: ignored until one lands near here. */
  private awaiting: number | null = null;
  /** A preview stops here (set seconds). */
  private stopAt: number | null = null;
  private saveSeq = 0;
  /** Saves run one after another, so the library ends with the last edit. */
  private saving: Promise<void> = Promise.resolve();
  private offs: Promise<() => void>[];
  /** The player's last report (set seconds) and when it came (ms). */
  private heard = { pos: 0, at: 0 };
  private frame = 0;

  constructor() {
    this.offs = [
      listen<number>("mix:position", (e) => {
        if (this.awaiting != null) {
          if (Math.abs(e.payload - this.awaiting) > 1.5) return;
          this.awaiting = null;
        }
        this.heard = { pos: e.payload, at: performance.now() };
        if (!this.playing) this.position = e.payload;
        if (this.stopAt != null && e.payload >= this.stopAt) this.pause();
      }),
      listen("mix:ended", () => {
        this.playing = false;
        this.stopAt = null;
      }),
      listen<string>("mix:error", (e) => (app.error = t("planner.mix.error", { error: e.payload }))),
      listen<number>("mix:levels", (e) => {
        if (e.payload === this.setId) this.load(e.payload);
      }),
    ];
  }

  /** While playing: move the head every frame, between the player's reports. */
  private tick = () => {
    this.frame = 0;
    if (!this.playing) return;
    this.position = playhead(this.heard.pos, this.heard.at, performance.now());
    this.frame = requestAnimationFrame(this.tick);
  };

  private follow() {
    if (!this.frame) this.frame = requestAnimationFrame(this.tick);
  }

  dispose() {
    cancelAnimationFrame(this.frame);
    this.offs.forEach((off) => off.then((f) => f()));
    mix.stop();
  }

  // ---- loading ----

  async load(setId: number, opts: { level?: string; curve?: string; regenerate?: boolean } = {}) {
    if (setId !== this.setId) this.reset(setId);
    this.busy = true;
    try {
      const data = await mix.load(setId, opts);
      if (setId !== this.setId) return; // another set meanwhile
      this.data = data;
      this.sel = Math.min(this.sel, Math.max(0, data.doc.transitions.length - 1));
    } catch (e) {
      if (setId !== this.setId) return;
      this.data = null;
      app.error = t("planner.mix.error", { error: String(e) });
    } finally {
      this.busy = false;
    }
  }

  /** Another set: stop, start over. */
  reset(setId: number | null) {
    mix.stop();
    this.setId = setId;
    this.data = null;
    this.playing = false;
    this.looping = false;
    this.position = 0;
    this.sel = 0;
    this.stopAt = this.awaiting = null;
    this.history = new History();
    this.canUndo = this.canRedo = false;
  }

  // ---- what is selected ----

  get transition(): MixTransitionDoc | null {
    return this.data?.doc.transitions[this.sel] ?? null;
  }

  /** Set seconds [start, end] of the selected transition. */
  get span(): [number, number] | null {
    return this.data?.timeline.transitions[this.sel] ?? null;
  }

  /** Seconds per beat of the set where the selected transition is. */
  get beatSecs(): number {
    return 60 / (this.data?.timeline.setBpm[this.sel] || 120);
  }

  /** Beat window shown in the editor (relative to the transition start). */
  get window(): { x0: number; x1: number } {
    const t = this.transition;
    return { x0: -PAD_BEATS, x1: (t ? lengthBeats(t) : 64) + PAD_BEATS };
  }

  /** Play position in beats from the selected transition's start. */
  get beat(): number {
    const s = this.span;
    return s ? (this.position - s[0]) / this.beatSecs : -PAD_BEATS;
  }

  select(k: number) {
    if (!this.data || k < 0 || k >= this.data.doc.transitions.length) return;
    this.sel = k;
    if (this.looping) this.applyLoop();
  }

  /** Load the scrolling waveforms of a track once. */
  async ensureDetail(trackId: number) {
    if (trackId in this.details) return;
    this.details = { ...this.details, [trackId]: null };
    let got: Waveform[] | null = null;
    try {
      const d = await libApi.trackDetail(trackId);
      got = d.details.length ? d.details : null;
    } catch {
      got = null;
    }
    this.details = { ...this.details, [trackId]: got };
  }

  /** A track's waveform in the chosen style, else whichever it has. */
  wave(trackId: number | undefined): Waveform | null {
    if (trackId == null) return null;
    const all = this.details[trackId];
    return all?.find((w) => w.kind === this.waveStyle) ?? all?.[0] ?? null;
  }

  setWaveStyle(s: Style) {
    this.waveStyle = s;
    localStorage.setItem("wave-style", s);
  }

  setRowHeight(px: number) {
    this.rowHeight = Math.max(40, Math.min(160, Math.round(px)));
    localStorage.setItem("studio-row", String(this.rowHeight));
  }

  // ---- playback ----

  async playFrom(secs: number) {
    if (this.setId == null) return;
    this.position = secs;
    this.awaiting = secs;
    try {
      await mix.play(this.setId, secs);
      this.heard = { pos: secs, at: performance.now() };
      this.playing = true;
      this.follow();
      // A loop set before the player existed (or for another region) applies now.
      if (this.looping) this.applyLoop();
    } catch (e) {
      app.error = t("planner.mix.error", { error: String(e) });
    }
  }

  pause() {
    mix.pause();
    this.playing = false;
    this.stopAt = null;
  }

  /** Play from where the head is (from the start once at the end). */
  toggle() {
    if (this.playing) return this.pause();
    this.stopAt = null;
    const total = this.data?.timeline.total ?? 0;
    this.playFrom(this.position >= total - 0.5 ? 0 : this.position);
  }

  /** Play the selected transition from 8 bars before (inside its window: from the head). */
  playTransition() {
    if (this.playing) return this.pause();
    const s = this.span;
    if (!s) return;
    const from = s[0] - PAD_BEATS * this.beatSecs;
    const to = s[1] + PAD_BEATS * this.beatSecs;
    this.stopAt = this.looping ? null : to;
    this.playFrom(this.position > from && this.position < to ? this.position : Math.max(0, from));
  }

  /** Play transition `k` once, 8 bars around it (the Plan view's preview buttons). */
  preview(k: number) {
    this.select(k);
    const s = this.span;
    if (!s) return;
    this.stopAt = s[1] + PAD_BEATS * this.beatSecs;
    this.playFrom(Math.max(0, s[0] - PAD_BEATS * this.beatSecs));
  }

  seek(secs: number) {
    this.position = secs;
    this.heard = { pos: secs, at: performance.now() };
    this.stopAt = null;
    if (this.playing) {
      this.awaiting = secs;
      mix.seek(secs);
    }
  }

  toggleLoop() {
    if (this.looping) return this.stopLoop();
    this.looping = true;
    this.stopAt = null;
    this.applyLoop();
  }

  stopLoop() {
    if (!this.looping) return;
    this.looping = false;
    mix.loop(null, null);
  }

  private applyLoop() {
    const s = this.span;
    if (!s) return;
    const total = this.data?.timeline.total ?? s[1];
    const pad = PAD_BEATS * this.beatSecs;
    mix.loop(Math.max(0, s[0] - pad), Math.min(total, s[1] + pad));
  }

  // ---- editing ----

  /**
   * Change the selected transition. `save: false` while a drag is going on
   * (the gesture's last call saves); `record` keeps the state before in the
   * history (the first call of a gesture). A change that changes nothing is
   * dropped.
   */
  edit(fn: (t: MixTransitionDoc) => void, opts: { save?: boolean; record?: boolean } = {}): boolean {
    return this.editAt(this.sel, fn, opts);
  }

  /** False when nothing changed (and nothing was recorded or saved). */
  editAt(index: number, fn: (t: MixTransitionDoc) => void, opts: { save?: boolean; record?: boolean } = {}): boolean {
    const cur = this.data?.doc.transitions[index];
    if (!cur || !this.data) return false;
    const before = $state.snapshot(cur) as MixTransitionDoc;
    const next = $state.snapshot(cur) as MixTransitionDoc;
    fn(next);
    const same = JSON.stringify({ ...next, edited: true }) === JSON.stringify({ ...before, edited: true });
    if (same && opts.record !== false) return false;
    if (opts.record !== false) {
      this.history.push(index, before);
      this.syncHistory();
    }
    next.edited = true;
    this.data.doc.transitions[index] = next;
    if (opts.save !== false) this.save(index, next);
    return true;
  }

  /** Save the selected transition (after a drag). */
  commit() {
    const cur = this.transition;
    if (cur) this.save(this.sel, $state.snapshot(cur) as MixTransitionDoc);
  }

  private save(index: number, tr: MixTransitionDoc) {
    const setId = this.setId;
    const tracks = this.data?.doc.tracks;
    const from = tracks?.[index]?.id;
    const to = tracks?.[index + 1]?.id;
    if (setId == null || from == null || to == null) return;
    const seq = ++this.saveSeq;
    this.saving = this.saving.then(async () => {
      try {
        const res = await mix.saveTransition(setId, index, from, to, tr);
        if (seq !== this.saveSeq || setId !== this.setId) return;
        this.data = res;
        if (this.looping) this.applyLoop();
      } catch (e) {
        if (setId === this.setId) app.error = String(e);
      }
    });
  }

  private put(r: { index: number; t: MixTransitionDoc } | null) {
    if (!r || !this.data) return;
    this.data.doc.transitions[r.index] = r.t;
    this.sel = r.index;
    this.save(r.index, r.t);
    this.syncHistory();
    if (this.looping) this.applyLoop();
  }

  private current = (i: number) => $state.snapshot(this.data!.doc.transitions[i]) as MixTransitionDoc;

  undo() {
    if (this.data) this.put(this.history.undo(this.current));
  }

  redo() {
    if (this.data) this.put(this.history.redo(this.current));
  }

  private syncHistory() {
    this.canUndo = this.history.canUndo;
    this.canRedo = this.history.canRedo;
  }

  /** Ramp shape for `setRamp`. */
  rampShape = $state<"linear" | "smooth">("linear");

  /**
   * Every change on the selected knob, on both decks, becomes a ramp of
   * `bars` bars ending where it lands (0 = a cut), e.g. a gradual bass swap.
   */
  setRamp(bars: number) {
    const lane = this.lane;
    this.edit((t) => {
      // A deck without a curve on this knob stays without one.
      if (t.a[lane]?.length) t.a[lane] = applyRamp(t.a[lane]!, bars, this.rampShape);
      if (t.b[lane]?.length) t.b[lane] = applyRamp(t.b[lane]!, bars, this.rampShape);
    });
  }

  /** New technique or length: its default curves (start and cue-in stay). */
  private async regenerate(technique: string, bars: number) {
    const index = this.sel;
    const cur = this.transition;
    if (!cur) return;
    const [a, b] = await mix.curvesFor(technique, bars, cur.keyBeat);
    this.editAt(index, (t) => {
      t.technique = technique;
      t.bars = bars;
      t.a = a;
      t.b = b;
    });
  }

  setTechnique(id: string) {
    const cur = this.transition;
    if (cur && cur.technique !== id) this.regenerate(id, cur.bars);
  }

  setBars(n: number) {
    const cur = this.transition;
    if (cur && cur.bars !== n) this.regenerate(cur.technique, n);
  }

  resetToTechnique() {
    const cur = this.transition;
    if (cur) this.regenerate(cur.technique, cur.bars);
  }
}
