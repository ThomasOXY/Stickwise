import { test } from "node:test";
import assert from "node:assert/strict";
import { clampView, fit, follow, playhead, toSecs, toX, trackTime, zoomAt, type View } from "./studioMath.ts";

const near = (a: number, b: number, eps = 1e-9) => assert.ok(Math.abs(a - b) < eps, `${a} vs ${b}`);
const W = 1000;
const TOTAL = 3600;
const MAX = 40;

test("x and seconds are inverse", () => {
  const v: View = { start: 100, pxPerSec: 3.5 };
  near(toSecs(v, toX(v, 12.3)), 12.3);
});

test("zoom keeps the moment under the cursor", () => {
  const v: View = { start: 600, pxPerSec: 2 };
  const z = zoomAt(v, 300, 2, W, TOTAL, MAX);
  near(toSecs(z, 300), toSecs(v, 300));
  near(z.pxPerSec, 4);
});

test("never before the start or past the end", () => {
  const z = zoomAt({ start: 0, pxPerSec: 2 }, 10, 3, W, TOTAL, MAX);
  assert.ok(z.start >= 0);
  const end = clampView({ start: 3590, pxPerSec: 2 }, W, TOTAL, MAX);
  near(end.start, TOTAL - W / 2);
  const out = clampView({ start: 0, pxPerSec: 0.01 }, W, TOTAL, MAX);
  near(out.pxPerSec, W / TOTAL);
  near(clampView({ start: 0, pxPerSec: 999 }, W, TOTAL, MAX).pxPerSec, MAX);
});

test("fit shows the whole set", () => {
  const f = fit(W, TOTAL);
  near(toSecs(f, 0), 0);
  near(toSecs(f, W), TOTAL);
});

test("following the play head", () => {
  const v: View = { start: 0, pxPerSec: 10 };
  assert.deepEqual(follow(v, 50, W), v); // at 50 %
  const moved = follow(v, 90, W); // at 90 %
  near(toX(moved, 90), W * 0.25);
});

test("track time of a stretched segment", () => {
  near(trackTime({ track: 1, setStart: 64, setEnd: 300, trackStart: 2, ratio: 0.5 }, 74), 7);
});

test("following does not churn when the view cannot move", async () => {
  const { followIn } = await import("./studioMath.ts");
  const whole = fit(W, TOTAL);
  // Whole set in view, head near the start (left of the 20 % band): nothing can move.
  assert.equal(followIn(whole, 5, W, TOTAL, MAX), whole);
  // At the very start of a zoomed view: the view is already at 0.
  const z: View = { start: 0, pxPerSec: 10 };
  assert.equal(followIn(z, 2, W, TOTAL, MAX), z);
  // At the end of the set: already as far right as it goes.
  const end = clampView({ start: TOTAL, pxPerSec: 10 }, W, TOTAL, MAX);
  assert.equal(followIn(end, TOTAL - 1, W, TOTAL, MAX), end);
  // A real move still happens.
  const moved = followIn(z, 95, W, TOTAL, MAX);
  assert.notEqual(moved, z);
  near(toX(moved, 95), W * 0.25);
});

test("playhead moves on between position updates, never far past the last one", () => {
  assert.equal(playhead(10, 1000, 1000), 10);
  assert.equal(playhead(10, 1000, 1020), 10.02);
  assert.equal(playhead(10, 1000, 1500), 10.08, "a late update does not let the head run away");
  assert.equal(playhead(10, 1000, 990), 10, "never behind what was heard");
});
