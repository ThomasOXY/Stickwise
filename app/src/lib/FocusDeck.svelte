<script lang="ts">
  import type { MixTrack, Waveform } from "./api";
  import { keyColor } from "./format";
  import { t } from "./i18n.svelte";
  import { beatMap, snapBar, valueAt, type MixPoint } from "./mixMath";
  import { app } from "./state.svelte";
  import { DETAIL_RATE, paint } from "./waveform";

  let {
    deck,
    track,
    index,
    anchor,
    x0,
    x1,
    active,
    wave,
    volume,
    beat,
    tempoText = "",
    height,
    ondrag,
  }: {
    deck: "a" | "b";
    track: MixTrack;
    /** Position of the track in the set (0-based). */
    index: number;
    /** Beat of this track at the transition's beat 0 (A: start, B: cue-in). */
    anchor: number;
    /** Beat window (relative to the transition start). */
    x0: number;
    x1: number;
    /** Editable part of the window. */
    active: [number, number];
    wave: Waveform | null;
    /** This deck's volume curve: the waveform darkens where it is down. */
    volume: MixPoint[] | undefined;
    beat: number;
    tempoText?: string;
    height: number;
    /** Dragging A moves the transition start (beats); `done` at the end. */
    ondrag?: (startAtBeat: number, done: boolean) => void;
  } = $props();

  const GUTTER = 72;
  const TITLE = 20;
  let w = $state(800);
  const span = $derived(x1 - x0);
  const bx = (b: number) => ((b - x0) / span) * w;
  const map = $derived(beatMap(track));
  /** Where the track exists in the window (beats), so the block can be framed. */
  const startBeat = $derived(map.beatAt(0) - anchor);
  const endBeat = $derived(map.beatAt(track.duration * 1000) - anchor);
  const key = $derived(app.trackById.get(track.id)?.key ?? "");

  let canvas: HTMLCanvasElement | undefined = $state();
  let shade: HTMLCanvasElement | undefined = $state();

  $effect(() => {
    void [w, height, x0, x1, anchor, wave];
    if (!canvas) return;
    const at = map.msAt(anchor) / 1000;
    const per = 60 / map.bpmAt(anchor);
    if (wave) paint(canvas, wave, DETAIL_RATE, at + x0 * per, at + x1 * per);
    else canvas.getContext("2d")?.clearRect(0, 0, canvas.width, canvas.height);
  });

  // Turned-down stretches and the inactive edges, drawn over the waveform.
  $effect(() => {
    void [w, height, x0, x1, volume, active];
    if (!shade) return;
    const dpr = window.devicePixelRatio || 1;
    const H = height - TITLE;
    shade.width = Math.round(w * dpr);
    shade.height = Math.round(H * dpr);
    const g = shade.getContext("2d")!;
    g.scale(dpr, dpr);
    for (let x = 0; x < w; x += 2) {
      const b = x0 + (x / w) * span;
      const off = b < active[0] || b > active[1];
      const v = valueAt(volume, b, 1);
      const a = off ? 0.6 : (1 - v) * 0.7;
      if (a > 0.01) {
        g.fillStyle = `rgba(11, 12, 14, ${a})`;
        g.fillRect(x, 0, 2, H);
      }
    }
  });

  function drag(e: PointerEvent) {
    if (!ondrag || e.button !== 0) return;
    const el = e.currentTarget as HTMLElement;
    el.setPointerCapture(e.pointerId);
    const sx = e.clientX;
    const from = anchor;
    let last = from;
    let sent = false;
    const move = (ev: PointerEvent) => {
      const next = snapBar((from - ((ev.clientX - sx) / w) * span) / 4, ev.shiftKey) * 4;
      if (next === last) return;
      last = next;
      sent = true;
      ondrag(next, false);
    };
    const end = () => {
      el.removeEventListener("pointermove", move);
      el.removeEventListener("pointerup", end);
      el.removeEventListener("pointercancel", end);
      el.removeEventListener("lostpointercapture", end);
      if (sent) ondrag(last, true);
      sent = false;
    };
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerup", end);
    el.addEventListener("pointercancel", end);
    el.addEventListener("lostpointercapture", end);
  }

  const head = $derived(bx(beat));
  const left = $derived(Math.max(0, bx(startBeat)));
  const right = $derived(Math.min(w, bx(endBeat)));
</script>

<div class="deck {deck}" style:height="{height}px">
  <div class="gutter" style:width="{GUTTER - 10}px">
    <b>{deck.toUpperCase()}</b><span>{t("planner.studio.deck")}</span>
  </div>
  <div class="area" bind:clientWidth={w} class:drag={!!ondrag} onpointerdown={drag} role="presentation" title={ondrag ? t("planner.editor.dragStart") : undefined}>
    {#if right > left}
      <div class="block" style:left="{left}px" style:width="{right - left}px">
        <div class="title" style:height="{TITLE}px">
          <b>{index + 1}</b> {track.title}
          {#if key}<i style:background={keyColor(key)}></i><span class="meta">{key}</span>{/if}
          <span class="meta">{tempoText || track.bpm.toFixed(1)}</span>
        </div>
      </div>
    {/if}
    <canvas class="wave" bind:this={canvas} style:top="{TITLE}px" style:height="{height - TITLE}px"></canvas>
    <canvas class="shade" bind:this={shade} style:top="{TITLE}px" style:height="{height - TITLE}px"></canvas>
    {#if head >= 0 && head <= w}<span class="head" style:left="{head}px"></span>{/if}
  </div>
</div>

<style>
  .deck {
    display: flex;
    border-bottom: 1px solid var(--hairline);
  }
  .gutter {
    flex: none;
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 2px;
    padding-left: 14px;
    border-left: 3px solid var(--accent);
    margin-left: 10px;
    box-sizing: border-box;
  }
  .deck.b .gutter {
    border-left-color: var(--hc-f);
  }
  .gutter b {
    font: 700 16px var(--font-readout);
    color: var(--accent);
  }
  .deck.b .gutter b {
    color: var(--hc-f);
  }
  .gutter span {
    font-size: 11px;
    color: var(--text-3);
  }
  .area {
    position: relative;
    flex: 1;
    min-width: 0;
    overflow: hidden;
  }
  .area.drag {
    cursor: ew-resize;
  }
  .block {
    position: absolute;
    top: 0;
    bottom: 4px;
    border-radius: 6px;
    box-shadow: inset 0 0 0 1.5px color-mix(in srgb, var(--accent) 70%, transparent);
    background: color-mix(in srgb, var(--accent) 5%, transparent);
  }
  .deck.b .block {
    box-shadow: inset 0 0 0 1.5px color-mix(in srgb, var(--hc-f) 70%, transparent);
    background: color-mix(in srgb, var(--hc-f) 5%, transparent);
  }
  .title {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 0 8px;
    font-size: 11.5px;
    color: var(--text);
    white-space: nowrap;
    overflow: hidden;
    border-radius: 6px 6px 0 0;
    background: color-mix(in srgb, var(--accent) 14%, transparent);
  }
  .deck.b .title {
    background: color-mix(in srgb, var(--hc-f) 14%, transparent);
  }
  .title b {
    font: 700 12px var(--font-readout);
    color: var(--accent);
  }
  .deck.b .title b {
    color: var(--hc-f);
  }
  .title i {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    flex: none;
  }
  .meta {
    font: 600 11px var(--font-readout);
    color: var(--text-3);
  }
  canvas {
    position: absolute;
    left: 0;
    width: 100%;
    pointer-events: none;
  }
  .head {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 2px;
    margin-left: -1px;
    background: var(--accent);
    pointer-events: none;
  }
</style>
