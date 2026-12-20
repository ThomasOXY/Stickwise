// Set Mix math for the editor, mirroring crates/mix-engine (beats.rs, doc.rs).
// Plain TypeScript without enums or namespaces, so `node --test` can strip
// the types and run it (npm test).

export type Shape = "linear" | "hold" | "smooth";
export type Lane = "volume" | "low" | "mid" | "high" | "filter" | "echo";
export interface MixPoint {
  beat: number;
  value: number;
  shape: Shape;
}
export type MixCurve = MixPoint[];
export type DeckCurves = Record<Lane, MixCurve>;

export interface MixTrack {
  id: number;
  title: string;
  path: string;
  bpm: number;
  /** (ms, beat in bar) from the analysis or the DJ's grid; empty = no grid. */
  beats: [number, number][];
  duration: number;
  gainDb: number;
  startBeat: number;
}

export interface MixTransitionDoc {
  technique: string;
  startAtBeat: number;
  cueInBeat: number;
  bars: number;
  keyBeat: number | null;
  tempoMode: "hold" | "native" | "ramp";
  a: Partial<DeckCurves>;
  b: Partial<DeckCurves>;
  edited: boolean;
}

export const KILL_DB = -60;
export const LANE_FLOOR_DB = -26;
export const FALLBACK_BPM = 120;

export const LANES: { id: Lane; min: number; max: number; def: number }[] = [
  { id: "volume", min: 0, max: 1, def: 1 },
  { id: "low", min: LANE_FLOOR_DB, max: 6, def: 0 },
  { id: "mid", min: LANE_FLOOR_DB, max: 6, def: 0 },
  { id: "high", min: LANE_FLOOR_DB, max: 6, def: 0 },
  { id: "filter", min: -1, max: 1, def: 0 },
  { id: "echo", min: 0, max: 1, def: 0 },
];
export const lane = (id: Lane) => LANES.find((l) => l.id === id)!;
const isEq = (id: Lane) => id === "low" || id === "mid" || id === "high";

export interface BeatMap {
  msAt(beat: number): number;
  beatAt(ms: number): number;
  bpmAt(beat: number): number;
}

function fromMs(beatsMs: number[], firstDownbeat: number): BeatMap {
  const n = beatsMs.length;
  const before = beatsMs[1] - beatsMs[0];
  const after = beatsMs[n - 1] - beatsMs[n - 2];
  const extended = (beat: number) => {
    const i = beat + firstDownbeat;
    if (i <= 0) return beatsMs[0] + i * before;
    if (i >= n - 1) return beatsMs[n - 1] + (i - (n - 1)) * after;
    const k = Math.floor(i);
    return beatsMs[k] + (i - k) * (beatsMs[k + 1] - beatsMs[k]);
  };
  return {
    msAt: (beat) => Math.max(0, extended(beat)),
    beatAt(ms) {
      let i: number;
      if (ms <= beatsMs[0]) i = (ms - beatsMs[0]) / before;
      else if (ms >= beatsMs[n - 1]) i = n - 1 + (ms - beatsMs[n - 1]) / after;
      else {
        let lo = 0;
        let hi = n - 1;
        while (hi - lo > 1) {
          const m = (lo + hi) >> 1;
          if (beatsMs[m] <= ms) lo = m;
          else hi = m;
        }
        i = lo + (ms - beatsMs[lo]) / (beatsMs[lo + 1] - beatsMs[lo]);
      }
      return i - firstDownbeat;
    },
    bpmAt(beat) {
      const a = extended(beat - 8);
      const b = extended(beat + 8);
      return b > a ? (60000 * 16) / (b - a) : FALLBACK_BPM;
    },
  };
}

/** A steady grid: `bpm` (≤ 0 → 120) with a downbeat at `anchorMs`. */
export function constantMap(bpm: number, anchorMs: number, durationMs: number): BeatMap {
  const b = bpm > 0 ? bpm : FALLBACK_BPM;
  const period = 60000 / b;
  const before = Math.max(0, Math.floor(anchorMs / period));
  const start = anchorMs - before * period;
  const count = Math.max(2, Math.ceil((Math.max(durationMs, anchorMs) - start) / period) + 1);
  return fromMs(
    Array.from({ length: count }, (_, k) => start + k * period),
    before,
  );
}

/** A track's beats, or a steady guess when it has no grid. */
export function beatMap(t: MixTrack): BeatMap {
  const ms = t.beats.map((b) => b[0]).filter((v, i, a) => i === 0 || v > a[i - 1]);
  if (ms.length < 2) return constantMap(t.bpm, 0, t.duration * 1000);
  const first = Math.max(0, t.beats.findIndex((b) => b[1] === 1));
  return fromMs(ms, first);
}

export function valueAt(points: MixPoint[] | undefined, beat: number, def: number): number {
  if (!points?.length) return def;
  if (beat <= points[0].beat) return points[0].value;
  for (let i = 1; i < points.length; i++) {
    if (beat < points[i].beat) {
      const a = points[i - 1];
      const z = points[i];
      const span = z.beat - a.beat;
      if (span <= 0) return z.value;
      const x = (beat - a.beat) / span;
      const f = a.shape === "hold" ? 0 : a.shape === "smooth" ? x * x * (3 - 2 * x) : x;
      return a.value + (z.value - a.value) * f;
    }
  }
  return points[points.length - 1].value;
}

/** Every lane of a deck at a beat. */
export function deckAt(c: Partial<DeckCurves>, beat: number): Record<Lane, number> {
  const out = {} as Record<Lane, number>;
  for (const l of LANES) out[l.id] = valueAt(c[l.id], beat, l.def);
  return out;
}

/** Real length: up to where A's volume reaches 0, else the asked-for bars. */
export function lengthBeats(t: MixTransitionDoc): number {
  const vol = t.a.volume ?? [];
  for (let i = vol.length - 1; i >= 0; i--) if (vol[i].value <= 0) return Math.max(0, vol[i].beat);
  return t.bars * 4;
}

export const snapBeat = (beat: number, fine: boolean) => (fine ? Math.round(beat * 4) / 4 : Math.round(beat));
export const snapBar = (bar: number, phrase: boolean) => (phrase ? Math.round(bar / 16) * 16 : Math.round(bar));

/** 0..1 height of a value in its lane (EQ: kill at 0). */
export function toY(id: Lane, v: number): number {
  const l = lane(id);
  const c = Math.min(l.max, Math.max(l.min, v));
  return (c - l.min) / (l.max - l.min);
}

/** Value for a 0..1 height (EQ at the floor or below = kill). */
export function fromY(id: Lane, y: number): number {
  const l = lane(id);
  const v = l.min + Math.min(1, Math.max(0, y)) * (l.max - l.min);
  return isEq(id) && v <= l.min + 0.5 ? KILL_DB : v;
}

export function nextShape(s: Shape): Shape {
  return s === "linear" ? "hold" : s === "hold" ? "smooth" : "linear";
}

/** How a value reads in the editor; `words` are the translated "kill" and "off". */
export function valueLabel(id: Lane, v: number, words: { kill: string; off: string } = { kill: "kill", off: "off" }): string {
  if (id === "volume" || id === "echo") return `${Math.round(v * 100)} %`;
  if (id === "filter") return Math.abs(v) < 0.02 ? words.off : v < 0 ? `LP ${Math.round(-v * 100)}` : `HP ${Math.round(v * 100)}`;
  return v <= LANE_FLOOR_DB ? words.kill : `${v > 0 ? "+" : ""}${v.toFixed(1)} dB`;
}

/** Undo history of edited transitions: each entry remembers which one it was. */
export class History {
  private past: { index: number; t: string }[] = [];
  private future: { index: number; t: string }[] = [];
  private capacity: number;
  constructor(capacity = 100) {
    this.capacity = capacity;
  }

  /** Remember transition `index` as it was before an edit. */
  push(index: number, before: MixTransitionDoc) {
    this.past.push({ index, t: JSON.stringify(before) });
    if (this.past.length > this.capacity) this.past.shift();
    this.future = [];
  }

  /** The transition to put back, swapping in what it is now for redo. */
  undo(current: (index: number) => MixTransitionDoc): { index: number; t: MixTransitionDoc } | null {
    const e = this.past.pop();
    if (!e) return null;
    this.future.push({ index: e.index, t: JSON.stringify(current(e.index)) });
    return { index: e.index, t: JSON.parse(e.t) };
  }

  redo(current: (index: number) => MixTransitionDoc): { index: number; t: MixTransitionDoc } | null {
    const e = this.future.pop();
    if (!e) return null;
    this.past.push({ index: e.index, t: JSON.stringify(current(e.index)) });
    return { index: e.index, t: JSON.parse(e.t) };
  }

  get canUndo() {
    return this.past.length > 0;
  }
  get canRedo() {
    return this.future.length > 0;
  }
}

/**
 * Turn the jumps of a curve (a `hold` point followed by another value) into
 * ramps of `bars` bars that end where the jump lands (0 = back to a hard
 * cut), with `shape` linear or smooth. Gradual stretches the DJ or the
 * technique drew (a long fade) stay as they are. A ramp made here starts at
 * a point repeating the plateau before it; that point is folded back first,
 * so a ramp can be made longer, shorter or a cut again.
 */
export function applyRamp(points: MixPoint[], bars: number, shape: "linear" | "smooth"): MixPoint[] {
  const pts: MixPoint[] = [];
  points.forEach((p, i) => {
    const prev = pts[pts.length - 1];
    const isRampStart = prev && prev.shape === "hold" && prev.value === p.value && i < points.length - 1 && points[i + 1].value !== p.value;
    if (!isRampStart) pts.push({ ...p });
  });
  const len = Math.max(0, bars) * 4;
  const out: MixPoint[] = [];
  for (let i = 0; i < pts.length; i++) {
    const p = pts[i];
    const next = pts[i + 1];
    if (!next || next.value === p.value || p.shape !== "hold") {
      out.push(p);
      continue;
    }
    const start = Math.max(p.beat, next.beat - len);
    if (len > 0 && start > p.beat + 1e-6) {
      out.push(p);
      out.push({ beat: start, value: p.value, shape });
    } else if (len > 0) out.push({ ...p, shape });
    else out.push(p);
  }
  return out;
}
