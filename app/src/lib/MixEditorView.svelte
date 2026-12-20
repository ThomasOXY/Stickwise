<script lang="ts">
  import { TriangleAlert } from "@lucide/svelte";
  import { onDestroy } from "svelte";
  import CurveLane from "./CurveLane.svelte";
  import { keyColor } from "./format";
  import { t } from "./i18n.svelte";
  import LaneMinis from "./LaneMinis.svelte";
  import MixInspector from "./MixInspector.svelte";
  import MixStrip from "./MixStrip.svelte";
  import type { MixEditor } from "./mixEditor.svelte";
  import { LANES, type MixPoint } from "./mixMath";
  import { app } from "./state.svelte";
  import TransitionWaves from "./TransitionWaves.svelte";

  let { ed, warnings = [] }: { ed: MixEditor; warnings?: string[] } = $props();

  const data = $derived(ed.data);
  const tr = $derived(ed.transition);
  const a = $derived(data?.doc.tracks[ed.sel]);
  const b = $derived(data?.doc.tracks[ed.sel + 1]);
  // The window freezes while something is dragged, so the scale does not move under the pointer.
  let laneDrag = false;
  let startDrag = false;
  let win = $state({ x0: -32, x1: 96 });
  $effect(() => {
    const w = ed.window;
    if (!laneDrag && !startDrag) win = w;
  });
  const keyOf = (id: number | undefined) => (id != null ? app.trackById.get(id)?.key ?? "" : "");

  $effect(() => {
    if (a) ed.ensureDetail(a.id);
    if (b) ed.ensureDetail(b.id);
  });

  // A drag sends many changes: the history keeps the state before it, the
  // library gets the result when it ends.
  function laneChange(deck: "a" | "b", points: MixPoint[], done: boolean) {
    const lane = ed.lane;
    const applied = ed.edit((x) => {
      (deck === "a" ? x.a : x.b)[lane] = points;
    }, { save: done, record: !laneDrag });
    laneDrag = done ? false : laneDrag || applied;
    if (done) win = ed.window;
  }

  function startChange(beat: number, done: boolean) {
    const applied = ed.edit((x) => {
      x.startAtBeat = beat;
    }, { save: done, record: !startDrag });
    startDrag = done ? false : startDrag || applied;
    if (done) win = ed.window;
  }

  // Leaving the editor: the Plan view has no loop.
  onDestroy(() => ed.stopLoop());

  const TEXT_INPUTS = new Set(["text", "search", "number", "email", "url", "password"]);
  function onKey(e: KeyboardEvent) {
    const el = e.target as HTMLElement;
    const typing = (el instanceof HTMLInputElement && TEXT_INPUTS.has(el.type)) || el?.tagName === "TEXTAREA" || el?.isContentEditable;
    const overlay = app.toolsOpen || app.syncOpen || app.exportOpen || app.writeOpen || app.formatOpen || app.peerOpen || app.settingsFor !== undefined;
    if (typing || overlay || e.repeat) return;
    if (e.code === "Space") {
      e.preventDefault();
      ed.playTransition();
    } else if (e.key.toLowerCase() === "l" && !e.metaKey && !e.ctrlKey) {
      ed.toggleLoop();
    } else if (e.key.toLowerCase() === "z" && e.metaKey) {
      e.preventDefault();
      if (e.shiftKey) ed.redo();
      else ed.undo();
    }
  }
</script>

<svelte:window onkeydown={onKey} />

{#if data}
  <div class="editor">
    <div class="top">
      <MixStrip
        timeline={data.timeline}
        titles={data.doc.tracks.map((x) => x.title)}
        position={ed.position}
        onseek={(s) => ed.seek(s)}
        sel={ed.sel}
        edited={data.doc.transitions.map((x) => x.edited)}
        warn={data.doc.transitions.map((x) => x.tempoMode === "native")}
        zoom={ed.zoom}
        onselect={(k, secs) => {
          ed.select(k);
          ed.seek(secs);
        }}
      />
      <label class="zoom">
        <span class="eyebrow">{t("planner.editor.zoom")}</span>
        <input type="range" min="1" max="8" step="0.5" bind:value={ed.zoom} />
      </label>
    </div>

    {#if tr && a && b}
      <div class="body">
        <div class="main">
          <div class="head">
            <span class="eyebrow">{t("planner.editor.transition", { n: ed.sel + 1, count: data.doc.transitions.length })}</span>
            <span class="names">
              <span class="da">A</span> {a.title} <span class="keypill" style:--k={keyColor(keyOf(a.id))}>{keyOf(a.id) || "?"}</span>
              → <span class="db">B</span> {b.title} <span class="keypill" style:--k={keyColor(keyOf(b.id))}>{keyOf(b.id) || "?"}</span>
            </span>
            {#if tr.edited}<span class="badge">{t("planner.editor.edited")}</span>{/if}
          </div>
          {#if warnings.length}
            <ul class="warnings">
              {#each warnings as w}<li><TriangleAlert size={12} /> {w}</li>{/each}
            </ul>
          {/if}

          <TransitionWaves
            {a}
            {b}
            t={tr}
            x0={win.x0}
            x1={win.x1}
            detailA={ed.details[a.id] ?? null}
            detailB={ed.details[b.id] ?? null}
            beat={ed.beat}
            onstart={startChange}
          />

          <div class="lanebar">
            <div class="seg">
              {#each LANES as l (l.id)}
                <button class:on={ed.lane === l.id} onclick={() => (ed.lane = l.id)}><i class="dot l-{l.id}"></i>{t(`planner.editor.lanes.${l.id}`)}</button>
              {/each}
            </div>
            <span class="hint">{t("planner.editor.pointsHint")}</span>
          </div>
          {#each ["a", "b"] as const as deck (deck)}
            <div class="row">
              <span class="tag {deck}">{deck.toUpperCase()}</span>
              <CurveLane t={tr} {deck} lane={ed.lane} x0={win.x0} x1={win.x1} beat={ed.beat} onchange={(p, done) => laneChange(deck, p, done)} />
            </div>
          {/each}
          <LaneMinis t={tr} x0={win.x0} x1={win.x1} lane={ed.lane} onpick={(l) => (ed.lane = l)} />
        </div>
        <MixInspector {ed} />
      </div>
    {/if}
  </div>
{/if}

<style>
  .editor {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .top {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .zoom {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .zoom input {
    width: 150px;
    accent-color: var(--accent);
  }
  .body {
    flex: 1;
    min-height: 0;
    display: flex;
    gap: 12px;
  }
  .main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px;
    background: var(--surface-1);
    border-radius: 12px;
    overflow-y: auto;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 12px;
    flex-wrap: wrap;
  }
  .names {
    font-weight: 600;
  }
  .da {
    color: var(--accent);
  }
  .db {
    color: var(--hc-f);
  }
  .badge {
    padding: 1px 7px;
    border-radius: 5px;
    font-size: 11px;
    font-weight: 600;
    background: var(--accent-soft);
    color: var(--accent);
  }
  .warnings {
    list-style: none;
    margin: 0;
    padding: 0;
    font-size: 12px;
    color: var(--warning);
  }
  .warnings li {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .lanebar {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
    margin-top: 4px;
  }
  .lanebar .seg > button {
    height: 28px;
    padding: 0 10px;
    font-size: 12px;
  }
  .hint {
    font-size: 11px;
    color: var(--text-3);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .tag {
    width: 18px;
    font-size: 11px;
    font-weight: 700;
  }
  .tag.a {
    color: var(--accent);
  }
  .tag.b {
    color: var(--hc-f);
  }
  .dot {
    display: inline-block;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    margin-right: 6px;
  }
  .l-volume { background: var(--text); }
  .l-low { background: var(--hc-b); }
  .l-mid { background: var(--hc-d); }
  .l-high { background: var(--hc-g); }
  .l-filter { background: var(--hc-h); }
  .l-echo { background: var(--hc-e); }
</style>
