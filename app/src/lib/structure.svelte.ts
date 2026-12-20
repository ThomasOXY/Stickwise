// Structure analysis in the window: which tracks just got a new analysis
// (planner and deck reload), and sets applied before their analysis was
// done (the planner offers to apply them again).

import { listen } from "@tauri-apps/api/event";
import { t } from "./i18n.svelte";
import { app } from "./state.svelte";

class StructureState {
  /** Bumped on every finished batch; `last` holds its track ids. */
  version = $state(0);
  last: number[] = [];
  /** Sets applied while their tracks were still being analysed. */
  stale = $state<Set<number>>(new Set());
  private waiting = new Map<number, Set<number>>();
  private started = false;

  async init() {
    if (this.started) return;
    this.started = true;
    await listen<number[]>("structure-changed", (e) => this.changed(e.payload));
  }

  /** A set was applied while `pending` of its tracks were still queued. */
  appliedEarly(setId: number, pending: number[]) {
    if (pending.length) this.waiting.set(setId, new Set(pending));
  }

  reapplied(setId: number) {
    this.waiting.delete(setId);
    if (this.stale.has(setId)) this.stale = new Set([...this.stale].filter((s) => s !== setId));
  }

  private changed(ids: number[]) {
    this.last = ids;
    this.version++;
    for (const [setId, left] of this.waiting) {
      ids.forEach((id) => left.delete(id));
      if (left.size === 0) {
        this.waiting.delete(setId);
        this.stale = new Set([...this.stale, setId]);
        const name = app.library?.playlists.find((p) => p.id === setId)?.name ?? "";
        app.notice = t("planner.structure.reapplyNotice", { name });
      }
    }
    // The deck shows the new suggestion / notice.
    const deck = app.deck?.track.id;
    if (deck != null && app.deck?.source === "library" && ids.includes(deck)) app.reloadDeck();
  }
}

export const structure = new StructureState();
