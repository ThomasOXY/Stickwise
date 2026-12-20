// The assistant chat: messages, the agent's status, playlist changes waiting
// for the DJ. The agent runs in the Rust side (ACP); this only shows it.

import { listen } from "@tauri-apps/api/event";
import { assistantApi, type AssistantEvent, type AssistantPicker, type AssistantPreview, type AssistantStatus } from "./api";
import { app } from "./state.svelte";

export type Part =
  | { kind: "text"; text: string }
  | { kind: "tool"; id: string; name: string; status: string }
  | { kind: "rejected"; title: string }
  | { kind: "confirm"; id: number; preview: AssistantPreview; state: "waiting" | "applied" | "failed" | "declined" | "expired" };

export interface Message {
  role: "user" | "assistant";
  parts: Part[];
}

/** `mcp__stickwise__stickwise_search_tracks` → `search_tracks`. */
export function toolLabel(name: string): string {
  return name.replace(/^mcp__stickwise__/, "").replace(/^stickwise_/, "");
}

class AssistantState {
  open = $state(localStorage.getItem("assistant-open") === "1");
  width = $state(Number(localStorage.getItem("assistant-width")) || 380);
  status = $state<AssistantStatus | null>(null);
  messages = $state<Message[]>([]);
  /** idle, connecting (starting the agent), working (a turn runs). */
  phase = $state<"idle" | "connecting" | "working">("idle");
  error = $state<string | null>(null);
  quota = $state<unknown>(null);
  /** Model and effort lists from the agent (empty until it has started once). */
  pickers = $state<AssistantPicker[]>([]);
  /** The set open in the Mix studio and its selected transition. */
  studioSetId = $state<number | null>(null);
  studioTransition = $state<number | null>(null);
  private started = false;
  /** Events of older chats (before New chat) are dropped. */
  private chat = 0;

  ready = $derived(!!this.status && this.status.node && this.status.claude && this.status.adapter);
  busy = $derived(this.phase !== "idle");

  async init() {
    if (this.started) return;
    this.started = true;
    await listen<AssistantEvent>("assistant:event", (e) => this.onEvent(e.payload));
    if (this.open) this.refresh();
  }

  toggle(force?: boolean) {
    this.open = force ?? !this.open;
    localStorage.setItem("assistant-open", this.open ? "1" : "0");
    if (this.open) this.refresh();
  }

  setWidth(w: number) {
    this.width = Math.round(Math.min(640, Math.max(300, w)));
    localStorage.setItem("assistant-width", String(this.width));
  }

  async refresh() {
    try {
      this.status = await assistantApi.status();
      this.chat = Math.max(this.chat, this.status.chat);
      if (this.ready && this.pickers.length === 0) this.loadPickers();
    } catch (e) {
      this.error = String(e);
    }
  }

  async loadPickers() {
    try {
      this.pickers = await assistantApi.options();
    } catch {
      // The lists come with the first message instead.
    }
  }

  async choose(id: string, value: string) {
    try {
      this.pickers = await assistantApi.choose(id, value);
    } catch (e) {
      this.error = String(e);
    }
  }

  async install() {
    this.error = null;
    try {
      await assistantApi.install();
      await this.refresh();
    } catch (e) {
      this.error = String(e);
    }
  }

  private last(): Message {
    const m = this.messages[this.messages.length - 1];
    if (m?.role === "assistant") return m;
    const fresh: Message = { role: "assistant", parts: [] };
    this.messages.push(fresh);
    return this.messages[this.messages.length - 1];
  }

  private findConfirm(id: number) {
    for (const m of this.messages) for (const p of m.parts) if (p.kind === "confirm" && p.id === id) return p;
    return undefined;
  }

  private onEvent(ev: AssistantEvent) {
    if (ev.chat != null) {
      if (ev.chat < this.chat) return;
      this.chat = ev.chat;
    }
    switch (ev.type) {
      case "text": {
        const m = this.last();
        const p = m.parts[m.parts.length - 1];
        if (p?.kind === "text") p.text += ev.text;
        else m.parts.push({ kind: "text", text: ev.text });
        break;
      }
      case "toolCall":
        this.last().parts.push({ kind: "tool", id: ev.id, name: ev.name || ev.title, status: ev.status });
        break;
      case "toolUpdate":
        for (const m of this.messages) for (const p of m.parts) if (p.kind === "tool" && p.id === ev.id) p.status = ev.status;
        break;
      case "rejected":
        this.last().parts.push({ kind: "rejected", title: ev.title });
        break;
      case "confirm":
        this.last().parts.push({ kind: "confirm", id: ev.id, preview: ev.preview, state: "waiting" });
        break;
      case "confirmDone": {
        const p = this.findConfirm(ev.id);
        if (p) p.state = ev.state;
        break;
      }
      case "status":
        this.phase = ev.state;
        break;
      case "done":
        this.phase = "idle";
        break;
      case "error":
        this.phase = "idle";
        this.error = ev.message;
        this.expireWaiting();
        break;
      case "exited":
        if (this.phase !== "idle") this.error = ev.detail || null;
        this.expireWaiting();
        break;
      case "quota":
        this.quota = ev.status;
        break;
      case "auth":
        if (this.status) this.status.auth = ev.status;
        break;
      case "options":
        this.pickers = ev.options;
        break;
      case "installed":
        this.refresh();
        break;
    }
  }

  private expireWaiting() {
    for (const m of this.messages) for (const p of m.parts) if (p.kind === "confirm" && p.state === "waiting") p.state = "expired";
  }

  async send(text: string) {
    const t = text.trim();
    if (!t || this.busy) return;
    this.error = null;
    this.messages.push({ role: "user", parts: [{ kind: "text", text: t }] });
    this.phase = "connecting";
    try {
      await assistantApi.send(t, {
        playlistId: app.isLibrary && app.selection?.kind === "playlist" ? app.selection.id : null,
        selectedTrackIds: app.isLibrary ? app.selectedIds : [],
        studioSetId: app.studio ? this.studioSetId : null,
        studioTransition: app.studio ? this.studioTransition : null,
      });
    } catch (e) {
      this.phase = "idle";
      this.error = String(e);
    }
  }

  async stop() {
    await assistantApi.cancel().catch(() => {});
  }

  async reset() {
    const chat = await assistantApi.reset().catch(() => null);
    if (chat != null) this.chat = Math.max(this.chat, chat);
    this.messages = [];
    this.error = null;
    this.phase = "idle";
  }

  async answer(id: number, approve: boolean) {
    const ok = await assistantApi.confirm(id, approve).catch(() => false);
    const p = this.findConfirm(id);
    if (!ok && p && p.state === "waiting") p.state = "expired";
  }
}

export const assistant = new AssistantState();
