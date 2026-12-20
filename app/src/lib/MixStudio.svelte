<script lang="ts">
  import { ArrowLeft, ChevronLeft, ChevronRight, Info, Maximize2, Minus, Pause, Play, Plus, Redo2, Repeat, RotateCcw, Rows3, TriangleAlert, Undo2, X } from "@lucide/svelte";
  import { keyColor } from "./format";
  import { t } from "./i18n.svelte";
  import MixArrangement from "./MixArrangement.svelte";
  import type { MixEditor } from "./mixEditor.svelte";
  import { LANES, LANE_FLOOR_DB, lengthBeats, valueAt, valueLabel } from "./mixMath";
  import MixStrip from "./MixStrip.svelte";
  import { app } from "./state.svelte";
  import { clampView, fit, toSecs, zoomAt, type View } from "./studioMath";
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
  let fitted = false;
  $effect(() => {
    if (!fitted && width > 0 && data) {
      fitted = true;
      view = fit(width, total);
    }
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
  const words = $derived({ kill: t("planner.editor.kill"), off: t("planner.editor.off") });
  const lane = $derived(LANES.find((l) => l.id === ed.lane)!);
  const nowA = $derived(tr ? valueAt(tr.a[ed.lane], ed.beat, lane.def) : lane.def);
  const nowB = $derived(tr ? valueAt(tr.b[ed.lane], ed.beat, lane.def) : lane.def);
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

  // ---- keys ----
  const TEXT_INPUTS = new Set(["text", "search", "number", "email", "url", "password"]);
  function onKey(e: KeyboardEvent) {
    const el = e.target as HTMLElement;
    const typing = (el instanceof HTMLInputElement && TEXT_INPUTS.has(el.type)) || el?.tagName === "TEXTAREA" || el?.tagName === "SELECT" || el?.isContentEditable;
    if (typing || app.toolsOpen || app.settingsFor !== undefined) return;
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
    } else if (k === "ArrowRight") {
      e.preventDefault();
      step(1);
    } else if (k === "ArrowLeft") {
      e.preventDefault();
      step(-1);
    }
  }
</script>

<svelte:window onkeydown={onKey} />

{#if data}
  <div class="studio">
    <header class="bar">
      <button class="btn ghost" onclick={onplan} title="Esc"><ArrowLeft size={14} /> {t("planner.editor.plan")}</button>

      <div class="nav">
        <button class="btn icon ghost" onclick={() => step(-1)} disabled={ed.sel === 0} aria-label="◀"><ChevronLeft size={15} /></button>
        <span class="readout n">{ed.sel + 1}/{count}</span>
        <button class="btn icon ghost" onclick={() => step(1)} disabled={ed.sel >= count - 1} aria-label="▶"><ChevronRight size={15} /></button>
      </div>
      {#if a && b}
        <button class="names" onclick={focus} title={t("planner.studio.focus")}>
          <span class="da">{a.title}</span>
          <span class="keypill" style:--k={keyColor(keyOf(a.id))}>{keyOf(a.id) || "?"}</span>
          <span class="arrow">→</span>
          <span class="db">{b.title}</span>
          <span class="keypill" style:--k={keyColor(keyOf(b.id))}>{keyOf(b.id) || "?"}</span>
          {#if tr?.edited}<span class="badge">{t("planner.editor.edited")}</span>{/if}
        </button>
      {/if}

      {#if tr}
        <select value={tr.technique} onchange={(e) => ed.setTechnique((e.target as HTMLSelectElement).value)} aria-label={t("planner.editor.technique")}>
          {#each TECHNIQUES as id}<option value={id}>{t(`planner.editor.techniques.${id}`)}</option>{/each}
        </select>
        {#if tr.technique === "long-blend"}
          <div class="seg small" title={t("planner.editor.length")}>
            {#each LENGTHS as n}<button class:on={tr.bars === n} onclick={() => ed.setBars(n)}>{n}</button>{/each}
          </div>
        {:else}
          <span class="sub" title={t("planner.editor.lengthFixed")}>{t("planner.editor.realLength", { bars: Math.round(lengthBeats(tr) / 4) })}</span>
        {/if}
        <span class="tempo readout" class:warn={tr.tempoMode === "native"} title={tr.tempoMode === "native" ? t("planner.editor.tempoNative", { diff: fmt((b?.bpm ?? 0) - setBpm) }) : t("planner.editor.tempoHold", { from: (b?.bpm ?? 0).toFixed(1), to: setBpm.toFixed(1), pct: fmt(pitch) })}>
          {tr.tempoMode === "native" ? t("planner.editor.ownTempo") : `${fmt(pitch)} %`}
        </span>
      {/if}


      <div class="transport">
        <button class="btn primary icon" onclick={() => ed.toggle()} title="Space" aria-label={ed.playing ? t("planner.editor.pause") : t("planner.mix.play")}>
          {#if ed.playing}<Pause size={15} />{:else}<Play size={14} fill="currentColor" />{/if}
        </button>
        <button class="btn" onclick={() => { focus(); ed.playTransition(); }} title={t("planner.editor.play")}><Play size={12} /> {t("planner.studio.transition")}</button>
        <button class="btn icon" class:on={ed.looping} onclick={() => ed.toggleLoop()} title="{t('planner.editor.loop')} (L)" aria-label={t("planner.editor.loop")}><Repeat size={14} /></button>
        <button class="btn icon ghost" onclick={() => ed.undo()} disabled={!ed.canUndo} title="{t('planner.editor.undo')} (⌘Z)" aria-label={t("planner.editor.undo")}><Undo2 size={14} /></button>
        <button class="btn icon ghost" onclick={() => ed.redo()} disabled={!ed.canRedo} title="{t('planner.editor.redo')} (⇧⌘Z)" aria-label={t("planner.editor.redo")}><Redo2 size={14} /></button>
        <button class="btn icon ghost" onclick={() => ed.resetToTechnique()} title={t("planner.editor.reset")} aria-label={t("planner.editor.reset")}><RotateCcw size={14} /></button>
      </div>

      <div class="zoom">
        <button class="btn icon ghost" onclick={() => zoom(1 / 1.5)} title="−" aria-label="−"><Minus size={14} /></button>
        <button class="btn icon ghost" onclick={() => (view = fit(width, total))} title="0" aria-label={t("planner.studio.fit")}><Maximize2 size={13} /></button>
        <button class="btn icon ghost" onclick={() => zoom(1.5)} title="+" aria-label="+"><Plus size={14} /></button>
      </div>
      <div class="seg small" role="radiogroup" aria-label={t("planner.studio.waveStyle")} title={t("planner.studio.waveStyle")}>
        {#each STYLES as st}
          <button role="radio" aria-checked={ed.waveStyle === st} class:on={ed.waveStyle === st} onclick={() => ed.setWaveStyle(st)}>{STYLE_LABELS[st]}</button>
        {/each}
      </div>
      <label class="height" title={t("planner.studio.height")}>
        <Rows3 size={14} />
        <input type="range" min="40" max="160" step="4" value={ed.rowHeight} oninput={(e) => ed.setRowHeight(Number((e.target as HTMLInputElement).value))} aria-label={t("planner.studio.height")} />
      </label>
      <span class="info" title={stickText}><Info size={14} /></span>
      <button class="btn icon ghost" onclick={onclose} aria-label={t("planner.close")} title={t("planner.close")}><X size={15} /></button>
    </header>

    <div class="overview">
      <MixStrip
        timeline={data.timeline}
        titles={data.doc.tracks.map((x) => x.title)}
        position={ed.position}
        onseek={(s) => {
          view = clampView({ ...view, start: s - width / view.pxPerSec / 2 }, width, total, maxPx);
          ed.seek(s);
        }}
        sel={ed.sel}
        edited={data.doc.transitions.map((x) => x.edited)}
        warn={data.doc.transitions.map((x) => x.tempoMode === "native")}
        viewport={[view.start, toSecs(view, width)]}
      />
    </div>

    <div class="status">
      {#if warnings.length}
        <span class="warnings" title={warnings.join("\n")}><TriangleAlert size={12} /> {warnings[0]}{warnings.length > 1 ? ` (+${warnings.length - 1})` : ""}</span>
      {/if}
      <span class="now">
        <i class="dot l-{ed.lane}"></i>{t(`planner.editor.lanes.${ed.lane}`)}
        <span class="da">A</span> <b class="readout">{valueLabel(ed.lane, nowA, words)}</b>
        <span class="db">B</span> <b class="readout">{valueLabel(ed.lane, nowB, words)}</b>
      </span>
    </div>

    <MixArrangement {ed} bind:view bind:width maxPxPerSec={maxPx} onfocus={focus} />
  </div>
{/if}

<style>
  .studio {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .bar {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 40px;
    flex-wrap: nowrap;
    overflow: hidden;
  }
  .nav {
    display: flex;
    align-items: center;
  }
  .n {
    min-width: 34px;
    text-align: center;
    font-size: 14px;
  }
  .names {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    flex: 1 1 auto;
    overflow: hidden;
    border: 0;
    background: none;
    padding: 0 4px;
    font-weight: 600;
    font-size: 13px;
    white-space: nowrap;
  }
  .names .da,
  .names .db {
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 22vw;
  }
  .arrow {
    color: var(--text-3);
  }
  .da {
    color: var(--accent);
  }
  .db {
    color: var(--hc-f);
  }
  .badge {
    padding: 1px 6px;
    border-radius: 5px;
    font-size: 10.5px;
    background: var(--accent-soft);
    color: var(--accent);
  }
  select {
    height: 30px;
    border-radius: var(--r-control);
    border: 0;
    background: var(--surface-3);
    color: var(--text);
    padding: 0 8px;
    font: inherit;
    font-size: 12px;
  }
  .seg.small > button {
    height: 26px;
    padding: 0 8px;
    font-size: 11.5px;
  }
  .tempo {
    font-size: 14px;
    color: var(--text-2);
    white-space: nowrap;
  }
  .tempo.warn {
    color: var(--warning);
  }
  .transport,
  .zoom {
    display: flex;
    gap: 4px;
    align-items: center;
  }
  .btn.on {
    background: var(--accent-soft);
    color: var(--accent);
  }
  .height {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--text-3);
  }
  .height input {
    width: 80px;
    accent-color: var(--accent);
  }
  .info {
    display: flex;
    color: var(--text-3);
    cursor: help;
  }
  .sub {
    font-size: 12px;
    color: var(--text-3);
    white-space: nowrap;
  }
  .status {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    min-height: 18px;
    font-size: 12px;
  }
  .warnings {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--warning);
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .now {
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--text-3);
  }
  .now b {
    color: var(--text);
    font-size: 13px;
    min-width: 54px;
  }
  .dot {
    display: inline-block;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    margin-right: 2px;
  }
  .l-volume { background: var(--text); }
  .l-low { background: var(--hc-b); }
  .l-mid { background: var(--hc-d); }
  .l-high { background: var(--hc-g); }
  .l-filter { background: var(--hc-h); }
  .l-echo { background: var(--hc-e); }
</style>
