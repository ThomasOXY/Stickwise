import { test } from "node:test";
import assert from "node:assert/strict";
import {
  History,
  applyRamp,
  beatMap,
  constantMap,
  fromY,
  lengthBeats,
  nextShape,
  snapBar,
  snapBeat,
  toY,
  valueAt,
  type MixPoint,
  type MixTrack,
  type MixTransitionDoc,
} from "./mixMath.ts";

const near = (a: number, b: number, eps = 1e-9) => assert.ok(Math.abs(a - b) < eps, `${a} vs ${b}`);

test("constant grid", () => {
  const m = constantMap(120, 500, 10000);
  near(m.msAt(0), 500);
  near(m.msAt(4), 2500);
  near(m.beatAt(2500), 4);
  near(m.msAt(-1), 0);
  near(m.bpmAt(3), 120);
});

test("a track without a grid falls back to 120 BPM", () => {
  const t: MixTrack = { id: 1, title: "x", path: "", bpm: 0, beats: [], duration: 60, gainDb: 0, startBeat: 0 };
  near(beatMap(t).bpmAt(10), 120);
});

test("analysed beats with the downbeat third", () => {
  const beats: [number, number][] = Array.from({ length: 40 }, (_, k) => [100 + k * 500, ((k + 2) % 4) + 1]);
  const m = beatMap({ id: 1, title: "", path: "", bpm: 120, beats, duration: 30, gainDb: 0, startBeat: 0 });
  near(m.msAt(0), 1100);
  for (let b = -2; b < 30; b += 0.25) near(m.beatAt(m.msAt(b)), b, 1e-6);
});

test("curve shapes", () => {
  const p = (shape: MixPoint["shape"]): MixPoint[] => [
    { beat: 0, value: 0, shape },
    { beat: 4, value: 1, shape: "linear" },
  ];
  near(valueAt(p("linear"), 2, 9), 0.5);
  near(valueAt(p("hold"), 3.99, 9), 0);
  near(valueAt(p("hold"), 4, 9), 1);
  near(valueAt(p("smooth"), 2, 9), 0.5);
  near(valueAt([], 2, 9), 9);
});

test("length up to where A is gone", () => {
  const t: MixTransitionDoc = {
    technique: "long-blend",
    startAtBeat: 0,
    cueInBeat: 0,
    bars: 32,
    keyBeat: null,
    tempoMode: "hold",
    a: { volume: [{ beat: 64, value: 1, shape: "linear" }, { beat: 128, value: 0, shape: "linear" }] },
    b: {},
    edited: false,
  };
  assert.equal(lengthBeats(t), 128);
  assert.equal(lengthBeats({ ...t, a: {} }), 128);
});

test("snapping", () => {
  assert.equal(snapBeat(2.6, false), 3);
  assert.equal(snapBeat(2.6, true), 2.5);
  assert.equal(snapBar(23, true), 16);
  assert.equal(snapBar(23.4, false), 23);
});

test("lane scale", () => {
  assert.equal(fromY("low", 0), -60);
  near(toY("low", 0), 26 / 32);
  near(toY("low", -60), 0);
  near(fromY("volume", 0.5), 0.5);
  assert.equal(nextShape("smooth"), "linear");
});

test("history keeps which transition an edit belongs to", () => {
  const t = (n: number) => ({ technique: `t${n}` }) as MixTransitionDoc;
  const now = new Map<number, MixTransitionDoc>([
    [2, t(2)],
    [5, t(5)],
  ]);
  const h = new History();
  h.push(2, t(2));
  now.set(2, t(22));
  h.push(5, t(5));
  now.set(5, t(55));
  const cur = (i: number) => now.get(i)!;
  const u1 = h.undo(cur)!;
  assert.deepEqual([u1.index, u1.t.technique], [5, "t5"]);
  now.set(5, u1.t);
  const u2 = h.undo(cur)!;
  assert.deepEqual([u2.index, u2.t.technique], [2, "t2"]);
  now.set(2, u2.t);
  const r = h.redo(cur)!;
  assert.deepEqual([r.index, r.t.technique], [2, "t22"]);
});

test("ramps on a bass swap, and back to a cut", () => {
  const step: MixPoint[] = [
    { beat: 0, value: 0, shape: "hold" },
    { beat: 32, value: -60, shape: "linear" },
  ];
  const two = applyRamp(step, 2, "linear");
  assert.deepEqual(
    two.map((p) => [p.beat, p.value, p.shape]),
    [
      [0, 0, "hold"],
      [24, 0, "linear"],
      [32, -60, "linear"],
    ],
  );
  near(valueAt(two, 28, 9), -30);
  // Longer again after shortening.
  assert.deepEqual(applyRamp(two, 4, "smooth").map((p) => p.beat), [0, 16, 32]);
  assert.equal(applyRamp(two, 4, "smooth")[1].shape, "smooth");
  // A cut: hold until the change.
  const cut = applyRamp(two, 0, "linear");
  assert.deepEqual(cut.map((p) => [p.beat, p.shape]), [[0, "hold"], [32, "linear"]]);
  near(valueAt(cut, 31.9, 9), 0);
  // A ramp longer than the room there starts at the point before.
  assert.deepEqual(applyRamp(step, 16, "linear").map((p) => [p.beat, p.shape]), [[0, "linear"], [32, "linear"]]);
});

test("ramps leave gradual fades and the length alone", () => {
  const fade: MixPoint[] = [
    { beat: 64, value: 1, shape: "linear" },
    { beat: 128, value: 0, shape: "linear" },
  ];
  assert.deepEqual(applyRamp(fade, 2, "linear"), fade);
  assert.deepEqual(applyRamp(fade, 0, "linear"), fade);
  // Trailing repeat (the end of an edited volume) is kept.
  const tail: MixPoint[] = [
    { beat: 0, value: 1, shape: "hold" },
    { beat: 60, value: 0, shape: "linear" },
    { beat: 64, value: 0, shape: "linear" },
  ];
  assert.equal(applyRamp(tail, 1, "linear").at(-1)!.beat, 64);
  // Two jumps in one lane both ramp.
  const two: MixPoint[] = [
    { beat: 0, value: 0, shape: "hold" },
    { beat: 16, value: -60, shape: "hold" },
    { beat: 48, value: 0, shape: "linear" },
  ];
  assert.deepEqual(applyRamp(two, 1, "linear").map((p) => p.beat), [0, 12, 16, 44, 48]);
});
