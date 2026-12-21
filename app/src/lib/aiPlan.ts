// What "Run AI" on tracks means now that opening a set analyses them in the
// background too.

export interface AiPlan {
  /** ready: all have results; join: add to the running background queue; run: start a job. */
  kind: "ready" | "join" | "run";
  ids: number[];
}

/** `pending`: tracks of `ids` the background queue has not finished. */
export function aiPlan(ids: number[], analyzed: Set<number>, pending: number[]): AiPlan {
  const todo = [...new Set(ids)].filter((id) => !analyzed.has(id));
  if (todo.length === 0) return { kind: "ready", ids: [] };
  // Two CUE-DETR processes at once would only slow each other down.
  return { kind: todo.some((id) => pending.includes(id)) ? "join" : "run", ids: todo };
}
