import { test } from "node:test";
import assert from "node:assert/strict";
import { aiPlan } from "./aiPlan.ts";

test("tracks the background analysis already did are not started again", () => {
  assert.deepEqual(aiPlan([1, 2], new Set([1, 2]), []), { kind: "ready", ids: [] });
});

test("only tracks without a result run", () => {
  assert.deepEqual(aiPlan([1, 2, 2, 3], new Set([1]), []), { kind: "run", ids: [2, 3] });
});

test("while the background queue has some of them, the rest joins it", () => {
  assert.deepEqual(aiPlan([1, 2, 3], new Set([1]), [2]), { kind: "join", ids: [2, 3] });
  // Pending for its structure only, the AI result is there: nothing to do.
  assert.deepEqual(aiPlan([1], new Set([1]), [1]), { kind: "ready", ids: [] });
});
