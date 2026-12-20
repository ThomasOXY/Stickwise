<script lang="ts">
  import { listen } from "@tauri-apps/api/event";
  import { save } from "@tauri-apps/plugin-dialog";
  import { onDestroy } from "svelte";
  import { api, mix, type JobEvent } from "./api";
  import { ArrowLeft, Download, FolderOpen, ChevronDown, ChevronLeft, ChevronRight, Info, Lock, Maximize2, Minus, Pause, Play, Plus, Redo2, Repeat, RotateCcw, Rows3, SkipForward, Sparkles, Undo2, X } from "@lucide/svelte";
  import TransitionEditor from "./TransitionEditor.svelte";
  import { keyColor, time } from "./format";
  import { t } from "./i18n.svelte";
  import { untrack } from "svelte";
  import MixArrangement from "./MixArrangement.svelte";
  import type { MixEditor } from "./mixEditor.svelte";
  import { LANE_FLOOR_DB, lengthBeats } from "./mixMath";
  import { assistant } from "./assistant.svelte";
  import { app } from "./state.svelte";
  import { clampView, fit, rowOf, toSecs, toX, zoomAt, type View } from "./studioMath";
  import { STYLE_LABELS, type Style } from "./waveform";

  const STYLES: Style[] = ["three-band", "color", "mono"];

  let {
    ed,
    warnings = [],
    onplan,
    onclose,
  }: {
    ed: MixEditor;
    warnings?: string[];
    /** Back to the Plan view. */
    onplan: () => void;
    /** Leave the studio and the planner. */
    onclose: () => void;
  } = $props();

  const TECHNIQUES = ["long-blend", "breakdown-blend", "drop-swap", "double-drop", "echo-out"] as const;
  const LENGTHS = [8, 16, 32, 64];

  const data = $derived(ed.data);
  const tr = $derived(ed.transition);
  const a = $derived(data?.doc.tracks[ed.sel]);
  const b = $derived(data?.doc.tracks[ed.sel + 1]);
  const total = $derived(data?.timeline.total ?? 1);
  const count = $derived(data?.doc.transitions.length ?? 0);
  const keyOf = (id: number | undefined) => (id != null ? app.trackById.get(id)?.key ?? "" : "");

  // ---- the view of the arrangement ----
  let view = $state<View>({ start: 0, pxPerSec: 1 });
  let width = $state(0);
  /** At most 20 px per beat at the fastest tempo of the set. */
  const maxPx = $derived(20 * (Math.max(120, ...(data?.timeline.setBpm ?? [120])) / 60));
  // Until the DJ moves the view, it shows the whole set (also after the window
  // goes full screen); afterwards it is only kept inside the set.
  let lastFit: View | null = null;
  $effect(() => {
    const w = width;
    const tot = total;
    if (w <= 0 || !data) return;
    untrack(() => {
      const untouched = !lastFit || (view.start === lastFit.start && view.pxPerSec === lastFit.pxPerSec);
      if (untouched) {
        lastFit = fit(w, tot);
        view = lastFit;
      } else view = clampView(view, w, tot, maxPx);
    });
  });

  function zoom(factor: number) {
    const x = ed.position >= view.start && ed.position <= toSecs(view, width) ? (ed.position - view.start) * view.pxPerSec : width / 2;
    view = zoomAt(view, x, factor, width, total, maxPx);
  }

  /** Bring the selected transition into view (zoomed in enough to edit it). */
  function focus() {
    const s = ed.span;
    if (!s) return;
    const pad = 32 * ed.beatSecs;
    const want = Math.min(maxPx, Math.max(view.pxPerSec, width / (s[1] - s[0] + 2 * pad)));
    const start = s[0] - pad - Math.max(0, (width / want - (s[1] - s[0] + 2 * pad)) / 2);
    view = clampView({ start, pxPerSec: want }, width, total, maxPx);
  }

  function step(d: number) {
    ed.select(Math.max(0, Math.min(count - 1, ed.sel + d)));
    focus();
  }

  // ---- what the toolbar shows ----
  const setBpm = $derived(data?.timeline.setBpm[ed.sel] ?? 0);
  const pitch = $derived(b && b.bpm > 0 && setBpm > 0 ? (setBpm / b.bpm - 1) * 100 : 0);
  const fmt = (n: number) => `${n > 0 ? "+" : ""}${n.toFixed(1)}`;
  const bar = (beat: number) => Math.floor(beat / 4) + 1;
  const swapBeat = $derived(tr?.b.low?.find((p) => p.value > LANE_FLOOR_DB)?.beat ?? null);
  const stickText = $derived(
    tr && b
      ? [
          t("planner.editor.stickA", { title: b.title, bar: bar(tr.startAtBeat) }) +
            (swapBeat != null ? `, ${t("planner.editor.stickSwap", { bar: bar(tr.startAtBeat + swapBeat) })}` : ""),
          t("planner.editor.stickB", {
            bar: bar(tr.cueInBeat),
            tempo: tr.tempoMode === "native" ? t("planner.editor.ownTempo") : t("planner.editor.pitch", { pct: fmt(pitch) }),
          }),
        ].join("\n")
      : "",
  );

  // What the assistant sees as "this set" and "this transition".
  $effect(() => {
    assistant.studioSetId = ed.setId;
    assistant.studioTransition = ed.sel;
  });

  // ---- keys ----
  const TEXT_INPUTS = new Set(["text", "search", "number", "email", "url", "password"]);
  function onKey(e: KeyboardEvent) {
    const el = e.target as HTMLElement;
    const typing = (el instanceof HTMLInputElement && TEXT_INPUTS.has(el.type)) || el?.tagName === "TEXTAREA" || el?.tagName === "SELECT" || el?.isContentEditable;
    const sheet = app.toolsOpen || app.syncOpen || app.exportOpen || app.writeOpen || app.formatOpen || app.peerOpen || app.cloudFor != null || app.settingsFor !== undefined;
    if (typing || sheet) return;
    const onControl = el instanceof HTMLInputElement;
    const k = e.key;
    if (e.code === "Space") {
      e.preventDefault();
      if (!e.repeat) ed.toggle();
    } else if (k === "Escape") {
      onplan();
    } else if (k.toLowerCase() === "l" && !e.metaKey && !e.repeat) {
      ed.toggleLoop();
    } else if (k.toLowerCase() === "z" && e.metaKey) {
      e.preventDefault();
      if (e.shiftKey) ed.redo();
      else ed.undo();
    } else if (e.altKey && (e.code === "Equal" || e.code === "Minus")) {
      e.preventDefault();
      ed.setRowHeight(ed.rowHeight + (e.code === "Equal" ? 8 : -8));
    } else if ((k === "+" || k === "=") && !e.metaKey) {
      zoom(1.5);
    } else if (k === "-" && !e.metaKey) {
      zoom(1 / 1.5);
    } else if (k === "0" && !e.metaKey) {
      view = fit(width, total);
    } else if (k === "ArrowRight" && !onControl) {
      e.preventDefault();
      step(1);
    } else if (k === "ArrowLeft" && !onControl) {
      e.preventDefault();
      step(-1);
    }
  }

  // ---- the whole set above the editor: shown, or hidden to give the editor the room ----
  let collapsed = $state(localStorage.getItem("studio-collapsed") === "1");
  function toggleSet() {
    collapsed = !collapsed;
    localStorage.setItem("studio-collapsed", collapsed ? "1" : "0");
  }
  let focusX = $state<[number, number] | null>(null);
  let focusBottom = $state<[number, number] | null>(null);
  let stageW = $state(1000);

  // ---- export ----
  let exportOpen = $state(false);
  let exportFormat = $state<"wav" | "m4a">((localStorage.getItem("mix-export-format") as "wav" | "m4a") || "wav");
  let exportRange = $state<"set" | "transition" | "visible">("set");
  let job = $state<JobEvent | null>(null);
  let jobId: number | null = null;
  const offJob = listen<JobEvent>("job", (e) => {
    if (e.payload.id === jobId) job = e.payload;
  });
  onDestroy(() => offJob.then((f) => f()));

  function rangeFor(kind: typeof exportRange): [number, number] | null {
    if (kind === "transition" && ed.span) {
      const pad = 32 * ed.beatSecs;
      return [Math.max(0, ed.span[0] - pad), Math.min(total, ed.span[1] + pad)];
    }
    if (kind === "visible") return [Math.max(0, view.start), Math.min(total, toSecs(view, width))];
    return null;
  }

  async function startExport() {
    if (ed.setId == null) return;
    localStorage.setItem("mix-export-format", exportFormat);
    const name = (app.currentPlaylist?.name || "mix").replace(/[\\/:*?"<>|]+/g, "-");
    const path = await save({
      title: t("planner.studio.export"),
      defaultPath: `${name}.${exportFormat}`,
      filters: [{ name: exportFormat.toUpperCase(), extensions: [exportFormat] }],
    });
    if (!path) return;
    exportOpen = false;
    try {
      job = null;
      jobId = await mix.export(ed.setId, path, exportFormat, rangeFor(exportRange));
    } catch (e) {
      app.error = String(e);
    }
  }

  // ---- overview strip ----
  let ovW = $state(1000);
  const ov = (secs: number) => (secs / Math.max(1, total)) * ovW;
  function ovClick(e: MouseEvent) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const s = ((e.clientX - r.left) / r.width) * total;
    view = clampView({ ...view, start: s - width / view.pxPerSec / 2 }, width, total, maxPx);
    ed.seek(s);
  }
</script>

<svelte:window onkeydown={onKey} />

{#if data}
  <div class="studio" bind:clientWidth={stageW}>
    <header class="bar" class:windowed={app.studioWindowed} data-tauri-drag-region>
      <button class="btn ghost" onclick={onplan} title="Esc"><ArrowLeft size={14} /> {t("planner.editor.plan")}</button>
      <i class="div"></i>
      <div class="nav">
        <button class="btn icon ghost" onclick={() => step(-1)} disabled={ed.sel === 0} aria-label="◀"><ChevronLeft size={15} /></button>
        <span class="readout n">{ed.sel + 1} / {count}</span>
        <button class="btn icon ghost" onclick={() => step(1)} disabled={ed.sel >= count - 1} aria-label="▶"><ChevronRight size={15} /></button>
      </div>
      {#if a && b}
        <button class="pair" onclick={focus} title={t("planner.studio.focus")}>
          <span class="ca">{a.title}</span>
          <span class="keypill" style:--k={keyColor(keyOf(a.id))}>{keyOf(a.id) || "?"}</span>
          <span class="arrow">→</span>
          <span class="cb">{b.title}</span>
          <span class="keypill" style:--k={keyColor(keyOf(b.id))}>{keyOf(b.id) || "?"}</span>
          {#if tr?.edited}<span class="edited"><i></i>{t("planner.editor.edited")}</span>{/if}
        </button>
      {/if}
      <span class="spacer"></span>
      {#if tr}
        <label class="field technique">
          <select value={tr.technique} onchange={(e) => ed.setTechnique((e.target as HTMLSelectElement).value)} aria-label={t("planner.editor.technique")}>
            {#each TECHNIQUES as id}<option value={id}>{t(`planner.editor.techniques.${id}`)}</option>{/each}
          </select>
          <ChevronDown size={13} />
        </label>
        {#if tr.technique === "long-blend"}
          <label class="field" title={t("planner.editor.length")}>
            <select value={String(tr.bars)} onchange={(e) => ed.setBars(Number((e.target as HTMLSelectElement).value))}>
              {#each LENGTHS as n}<option value={String(n)}>{n}</option>{/each}
            </select>
            <span class="unit">{t("planner.studio.barsShort")}</span>
          </label>
        {:else}
          <span class="field static" title={t("planner.editor.lengthFixed")}><b class="readout">{Math.round(lengthBeats(tr) / 4)}</b><span class="unit">{t("planner.studio.barsShort")}</span></span>
        {/if}
        <span class="field static" class:warn={tr.tempoMode === "native"} title={tr.tempoMode === "native" ? t("planner.editor.tempoNative", { diff: fmt((b?.bpm ?? 0) - setBpm) }) : t("planner.editor.tempoHold", { from: (b?.bpm ?? 0).toFixed(1), to: setBpm.toFixed(1), pct: fmt(pitch) })}>
          <span class="cb">B</span>
          <b class="readout">{tr.tempoMode === "native" ? t("planner.editor.ownTempo") : `${fmt(pitch)} %`}</b>
          {#if tr.tempoMode !== "native"}<Lock size={11} />{/if}
        </span>
      {/if}
      <i class="div"></i>
      <div class="group">
        <button class="btn primary" onclick={() => ed.toggle()} title="Space">
          {#if ed.playing}<Pause size={14} /> {t("planner.editor.pause")}{:else}<Play size={13} /> {t("planner.studio.playSet")}{/if}
        </button>
        <button class="btn outline" onclick={() => { focus(); ed.playTransition(); }} title={t("planner.editor.play")}><SkipForward size={13} /> {t("planner.studio.transition")}</button>
        <button class="btn icon ghost" class:on={ed.looping} onclick={() => ed.toggleLoop()} title="{t('planner.editor.loop')} (L)" aria-label={t("planner.editor.loop")}><Repeat size={15} /></button>
        <button class="btn icon ghost" onclick={() => ed.undo()} disabled={!ed.canUndo} title="{t('planner.editor.undo')} (⌘Z)" aria-label={t("planner.editor.undo")}><Undo2 size={15} /></button>
        <button class="btn icon ghost" onclick={() => ed.redo()} disabled={!ed.canRedo} title="{t('planner.editor.redo')} (⇧⌘Z)" aria-label={t("planner.editor.redo")}><Redo2 size={15} /></button>
        <button class="btn icon ghost" onclick={() => ed.resetToTechnique()} title={t("planner.editor.reset")} aria-label={t("planner.editor.reset")}><RotateCcw size={15} /></button>
      </div>
      <i class="div"></i>
      <div class="group">
        <button class="btn icon ghost" onclick={() => zoom(1 / 1.5)} title="−" aria-label="−"><Minus size={15} /></button>
        <button class="btn icon ghost" onclick={() => (view = fit(width, total))} title="{t('planner.studio.fit')} (0)" aria-label={t("planner.studio.fit")}><Maximize2 size={14} /></button>
        <button class="btn icon ghost" onclick={() => zoom(1.5)} title="+" aria-label="+"><Plus size={15} /></button>
        <div class="seg small" role="radiogroup" aria-label={t("planner.studio.waveStyle")} title={t("planner.studio.waveStyle")}>
          {#each STYLES as st}
            <button role="radio" aria-checked={ed.waveStyle === st} class:on={ed.waveStyle === st} onclick={() => ed.setWaveStyle(st)}>{STYLE_LABELS[st]}</button>
          {/each}
        </div>
        <button class="btn icon ghost" class:on={!collapsed} onclick={toggleSet} title={t("planner.studio.collapse")} aria-label={t("planner.studio.collapse")}><Rows3 size={15} /></button>
        {#if !collapsed}
          <input class="height" type="range" min="40" max="160" step="4" value={ed.rowHeight} oninput={(e) => ed.setRowHeight(Number((e.target as HTMLInputElement).value))} title="{t('planner.studio.height')} (⌥ + / −)" aria-label={t("planner.studio.height")} />
        {/if}
        <button class="btn icon ghost" class:on={assistant.open} onclick={() => assistant.toggle()} title={t("assistant.open")} aria-label={t("assistant.title")}><Sparkles size={15} /></button>
        <div class="exp">
          <button class="btn icon ghost" class:on={exportOpen} onclick={() => (exportOpen = !exportOpen)} title={t("planner.studio.export")} aria-label={t("planner.studio.export")}><Download size={15} /></button>
          {#if exportOpen}
            <div class="pop" role="dialog" aria-label={t("planner.studio.export")}>
              <b>{t("planner.studio.export")}</b>
              <span class="plabel">{t("planner.studio.format")}</span>
              <div class="seg small">
                <button class:on={exportFormat === "wav"} onclick={() => (exportFormat = "wav")}>WAV · 24 bit</button>
                <button class:on={exportFormat === "m4a"} onclick={() => (exportFormat = "m4a")}>M4A · AAC 256</button>
              </div>
              <span class="plabel">{t("planner.studio.range")}</span>
              <div class="seg small col">
                <button class:on={exportRange === "set"} onclick={() => (exportRange = "set")}>{t("planner.studio.rangeSet", { time: time(total) })}</button>
                <button class:on={exportRange === "transition"} onclick={() => (exportRange = "transition")} disabled={!ed.span}>{t("planner.studio.rangeTransition")}</button>
                <button class:on={exportRange === "visible"} onclick={() => (exportRange = "visible")} disabled={collapsed}>{t("planner.studio.rangeVisible")}</button>
              </div>
              <p class="pnote">{t("planner.studio.exportNote")}</p>
              <button class="btn primary" onclick={startExport}><Download size={13} /> {t("planner.studio.exportGo")}</button>
            </div>
          {/if}
        </div>
        {#if job}
          <span class="jobchip" class:err={job.state === "error"} title={job.message || job.dest}>
            {#if job.state === "running"}
              <span class="readout">{Math.round((job.fraction ?? 0) * 100)} %</span>
              <button class="x" onclick={() => jobId != null && api.cancelJob(jobId)} aria-label={t("common.stop")}><X size={12} /></button>
            {:else if job.state === "done"}
              {t("planner.studio.exportDone")}
              <button class="x" onclick={() => job && api.reveal(job.dest)} title={t("planner.studio.reveal")} aria-label={t("planner.studio.reveal")}><FolderOpen size={12} /></button>
              <button class="x" onclick={() => (job = null)} aria-label={t("planner.close")}><X size={12} /></button>
            {:else}
              {job.state === "cancelled" ? t("planner.studio.exportStopped") : t("planner.studio.exportError")}
              <button class="x" onclick={() => (job = null)} aria-label={t("planner.close")}><X size={12} /></button>
            {/if}
          </span>
        {/if}
        <span class="info" title={stickText}><Info size={15} /></span>
        <button class="btn icon ghost" onclick={onclose} aria-label={t("planner.close")} title={t("planner.close")}><X size={15} /></button>
      </div>
    </header>

    <div class="overview">
      <div class="og"><b>{app.currentPlaylist?.name ?? ""}</b> <span class="readout">{time(total)}</span></div>
      <div class="ocanvas" bind:clientWidth={ovW} onclick={ovClick} role="presentation">
        {#each data.timeline.segments as s (s.track)}
          <span class="oseg" class:r1={rowOf(s.track) === 1} class:sel={s.track === ed.sel || s.track === ed.sel + 1} style:left="{ov(s.setStart)}px" style:width="{Math.max(1, ov(s.setEnd) - ov(s.setStart))}px"></span>
        {/each}
        {#each data.timeline.transitions as [s0, s1], i (i)}
          {#if data.doc.transitions[i]?.edited}<span class="odot" style:left="{ov((s0 + s1) / 2)}px"></span>{/if}
          {#if i === ed.sel}<span class="osel" style:left="{ov(s0)}px" style:width="{Math.max(3, ov(s1) - ov(s0))}px"></span>{/if}
        {/each}
        {#if !collapsed}<span class="oview" style:left="{ov(view.start)}px" style:width="{Math.max(4, ov(toSecs(view, width)) - ov(view.start))}px"></span>{/if}
        <span class="ohead" style:left="{ov(ed.position)}px"></span>
      </div>
    </div>

    {#if !collapsed}
      <MixArrangement {ed} bind:view bind:width maxPxPerSec={maxPx} onfocus={focus} bind:focusX />
      <svg class="wedge" width={stageW} height="30" aria-hidden="true">
        {#if focusX && focusBottom}
          <polygon points="{focusX[0]},0 {focusX[1]},0 {focusBottom[1]},30 {focusBottom[0]},30" />
          <line x1={focusX[0]} y1="0" x2={focusBottom[0]} y2="30" />
          <line x1={focusX[1]} y1="0" x2={focusBottom[1]} y2="30" />
        {/if}
      </svg>
    {/if}

    <TransitionEditor {ed} {warnings} expanded={collapsed} bind:focusBottom />

    <footer class="hints">
      <span><kbd>Space</kbd>{t("planner.studio.keys.play")}</span>
      <span><kbd>← →</kbd>{t("planner.studio.keys.nav")}</span>
      <span><kbd>{t("planner.studio.keysScroll")}</kbd>{t("planner.studio.keys.pan")}</span>
      <span><kbd>{t("planner.studio.keysZoom")}</kbd>{t("planner.studio.keys.zoom")}</span>
      <span><kbd>{t("planner.studio.keysClick")}</kbd>{t("planner.studio.keys.click")}</span>
      <span><kbd>{t("planner.studio.keysDbl")}</kbd>{t("planner.studio.keys.dbl")}</span>
      <span class="right">{t("planner.studio.oneMix", { total: time(total) })}</span>
    </footer>
  </div>
{/if}

<style>
  .studio {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    background: var(--bg);
    margin: -8px -14px -10px;
  }
  .bar {
    flex: none;
    height: 44px;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 12px;
    background: var(--surface-1);
    border-bottom: 1px solid var(--border);
    overflow: hidden;
  }
  .bar.windowed {
    padding-left: 84px;
  }
  .div {
    flex: none;
    width: 1px;
    height: 20px;
    background: var(--border);
  }
  .nav {
    display: flex;
    align-items: center;
  }
  .n {
    min-width: 44px;
    text-align: center;
    font-size: 15px;
  }
  .pair {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    border: 0;
    background: none;
    padding: 0 4px;
    font-size: 13px;
    font-weight: 500;
    white-space: nowrap;
    overflow: hidden;
  }
  .pair .ca,
  .pair .cb {
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 16vw;
  }
  .arrow {
    color: var(--text-3);
  }
  .ca {
    color: var(--accent);
  }
  .cb {
    color: var(--hc-f);
  }
  .edited {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 1px 8px;
    border-radius: 10px;
    font-size: 11px;
    color: var(--text-2);
    box-shadow: inset 0 0 0 1px var(--border);
  }
  .edited i {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--accent);
  }
  .spacer {
    flex: 1;
  }
  .field {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 28px;
    padding: 0 10px;
    border-radius: 8px;
    background: var(--surface-2);
    color: var(--text-2);
    font-size: 12.5px;
    white-space: nowrap;
  }
  .field select {
    appearance: none;
    border: 0;
    background: none;
    color: var(--text);
    font: inherit;
    padding: 0;
    cursor: pointer;
  }
  .field.technique select {
    padding-right: 4px;
  }
  .field b {
    color: var(--text);
    font-size: 14px;
  }
  .field.warn b {
    color: var(--warning);
  }
  .unit {
    color: var(--text-3);
    font-size: 11.5px;
  }
  .group {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .btn.outline {
    background: none;
    box-shadow: inset 0 0 0 1px var(--border);
  }
  .btn.on {
    background: var(--accent-soft);
    color: var(--accent);
  }
  .seg.small > button {
    height: 24px;
    padding: 0 9px;
    font-size: 11.5px;
  }
  .height {
    width: 64px;
    accent-color: var(--accent);
  }
  .exp {
    position: relative;
  }
  .pop {
    position: fixed;
    top: 48px;
    right: 60px;
    z-index: 30;
    width: 280px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 14px;
    border-radius: 12px;
    background: var(--surface-2);
    box-shadow: var(--shadow-pop), inset 0 0 0 1px var(--border);
  }
  .pop b {
    font-size: 13px;
  }
  .plabel {
    font-size: 11px;
    color: var(--text-3);
    margin-top: 4px;
  }
  .seg.col {
    flex-direction: column;
    align-items: stretch;
  }
  .seg.col > button {
    text-align: left;
  }
  .pnote {
    margin: 2px 0 4px;
    font-size: 11px;
    color: var(--text-3);
    line-height: 1.4;
  }
  .jobchip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 26px;
    padding: 0 6px 0 10px;
    border-radius: 13px;
    background: var(--accent-soft);
    color: var(--accent);
    font-size: 12px;
    white-space: nowrap;
  }
  .jobchip.err {
    background: var(--danger-soft);
    color: var(--danger);
  }
  .jobchip .x {
    display: inline-flex;
    border: 0;
    background: none;
    color: inherit;
    padding: 2px;
    cursor: pointer;
  }
  .info {
    display: flex;
    color: var(--text-3);
    cursor: help;
    padding: 0 4px;
  }
  .overview {
    flex: none;
    height: 32px;
    display: flex;
    align-items: center;
    background: var(--bg);
  }
  .og {
    flex: none;
    width: 72px;
    padding-left: 12px;
    font-size: 11px;
    color: var(--text-3);
    white-space: nowrap;
    overflow: hidden;
  }
  .og b {
    color: var(--text-2);
    font-weight: 600;
  }
  .ocanvas {
    position: relative;
    flex: 1;
    height: 22px;
    margin-right: 16px;
    border-radius: 4px;
    background: var(--surface-1);
    overflow: hidden;
    cursor: pointer;
  }
  .oseg {
    position: absolute;
    top: 3px;
    height: 7px;
    border-radius: 2px;
    background: color-mix(in srgb, var(--accent) 22%, transparent);
  }
  .oseg.r1 {
    top: 12px;
    background: color-mix(in srgb, var(--hc-f) 22%, transparent);
  }
  .oseg.sel {
    background: color-mix(in srgb, var(--accent) 60%, transparent);
  }
  .oseg.r1.sel {
    background: color-mix(in srgb, var(--hc-f) 60%, transparent);
  }
  .odot {
    position: absolute;
    top: 9px;
    width: 4px;
    height: 4px;
    margin-left: -2px;
    border-radius: 50%;
    background: var(--text);
  }
  .osel {
    position: absolute;
    top: 0;
    bottom: 0;
    background: color-mix(in srgb, var(--accent) 25%, transparent);
    box-shadow: inset 0 0 0 1px var(--accent);
    border-radius: 2px;
  }
  .oview {
    position: absolute;
    top: 0;
    bottom: 0;
    border-radius: 3px;
    box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.55);
    background: rgb(255 255 255 / 0.04);
  }
  .ohead {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 2px;
    margin-left: -1px;
    background: var(--accent);
  }
  .wedge {
    flex: none;
    display: block;
  }
  .wedge polygon {
    fill: rgb(242 163 58 / 0.06);
  }
  .wedge line {
    stroke: rgb(242 163 58 / 0.35);
    stroke-width: 1;
  }
  .hints {
    flex: none;
    height: 32px;
    display: flex;
    align-items: center;
    gap: 22px;
    padding: 0 20px;
    background: var(--surface-1);
    border-top: 1px solid var(--hairline);
    font-size: 11.5px;
    color: var(--text-3);
    white-space: nowrap;
    overflow: hidden;
  }
  .hints span {
    display: flex;
    align-items: center;
    gap: 7px;
  }
  .hints kbd {
    padding: 2px 6px;
    border-radius: 4px;
    background: var(--surface-3);
    color: var(--text-2);
    font: 500 11px var(--font-ui);
  }
  .hints .right {
    margin-left: auto;
  }
</style>
