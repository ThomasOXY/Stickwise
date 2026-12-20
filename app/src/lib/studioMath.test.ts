import { test } from "node:test";
import assert from "node:assert/strict";
import { clampView, fit, follow, toSecs, toX, trackTime, zoomAt, type View } from "./studioMath.ts";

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
