<script lang="ts">
  import type { MixTrack, MixTransitionDoc, Waveform } from "./api";
  import { t as tr } from "./i18n.svelte";
  import { beatMap, snapBar, valueAt } from "./mixMath";
  import { paint } from "./waveform";

  let {
    a,
    b,
    t,
    x0,
    x1,
    detailA,
    detailB,
    beat,
    onstart,
  }: {
    a: MixTrack;
    b: MixTrack;
    t: MixTransitionDoc;
    /** Beat window, relative to the transition start. */
    x0: number;
    x1: number;
    detailA: Waveform | null;
    detailB: Waveform | null;
    /** Play head, beats from the transition start. */
    beat: number;
    /** New start in A (beats); `done` when the drag ends. */
    onstart: (startAtBeat: number, done: boolean) => void;
  } = $props();

  const RATE = 150; // columns per second of the scrolling waveforms

  let waveA: HTMLCanvasElement | undefined = $state();
  let waveB: HTMLCanvasElement | undefined = $state();
  let overA: HTMLCanvasElement | undefined = $state();
  let overB: HTMLCanvasElement | undefined = $state();

  /** Track seconds of beat `x` of the window: linear from the anchor beat at its local tempo. */
  function seconds(track: MixTrack, anchor: number) {
    const m = beatMap(track);
    const at = m.msAt(anchor) / 1000;
    const per = 60 / m.bpmAt(anchor);
    return (x: number) => at + x * per;
  }

  function draw(wave: HTMLCanvasElement | undefined, over: HTMLCanvasElement | undefined, track: MixTrack, w: Waveform | null, anchor: number, deck: "a" | "b") {
    if (!wave || !over) return;
    const sec = seconds(track, anchor);
    if (w) paint(wave, w, RATE, sec(x0), sec(x1));
    else wave.getContext("2d")?.clearRect(0, 0, wave.width, wave.height);
    // Overlay: darker where this deck is turned down, bar and phrase lines, play head.
    const dpr = devicePixelRatio || 1;
    const W = over.clientWidth;
    const H = over.clientHeight;
    over.width = W * dpr;
    over.height = H * dpr;
    const g = over.getContext("2d")!;
    g.scale(dpr, dpr);
    const vol = (deck === "a" ? t.a : t.b).volume;
    for (let x = 0; x < W; x += 2) {
      const v = valueAt(vol, x0 + (x / W) * (x1 - x0), 1);
      if (v < 0.99) {
        g.fillStyle = `rgba(11, 12, 14, ${(1 - v) * 0.78})`;
        g.fillRect(x, 0, 2, H);
      }
    }
    for (let k = Math.ceil((anchor + x0) / 4) * 4; k <= anchor + x1; k += 4) {
      const x = ((k - anchor - x0) / (x1 - x0)) * W;
      g.fillStyle = k % 64 === 0 ? "rgba(255,255,255,.32)" : k % 16 === 0 ? "rgba(255,255,255,.14)" : "rgba(255,255,255,.05)";
      g.fillRect(x, 0, 1, H);
    }
  }

  // Repaint when the transition, the window, the waveforms or the size change;
  // the play head is its own element (it moves 30 times a second).
  let width = $state(0);
  $effect(() => {
    void width;
    draw(waveA, overA, a, detailA, t.startAtBeat, "a");
    draw(waveB, overB, b, detailB, t.cueInBeat, "b");
  });
  const head = $derived(((beat - x0) / (x1 - x0)) * 100);

  // Drag A sideways: the transition starts earlier or later in A (bars; Shift = 16-bar phrase).
  function drag(e: PointerEvent) {
    const el = e.currentTarget as HTMLElement;
    el.setPointerCapture(e.pointerId);
    const x = e.clientX;
    const from = t.startAtBeat;
    const W = el.clientWidth;
    let last = from;
    let sent = false;
    const move = (ev: PointerEvent) => {
      const delta = -((ev.clientX - x) / W) * (x1 - x0);
      const next = snapBar((from + delta) / 4, ev.shiftKey) * 4;
      if (next === last) return;
      last = next;
      sent = true;
      onstart(last, false);
    };
    // Whatever moved is saved when the gesture ends, even if it came back to the start.
    const end = () => {
      el.removeEventListener("pointermove", move);
      el.removeEventListener("pointerup", end);
      el.removeEventListener("pointercancel", end);
      el.removeEventListener("lostpointercapture", end);
      if (sent) onstart(last, true);
      sent = false;
    };
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerup", end);
    el.addEventListener("pointercancel", end);
    el.addEventListener("lostpointercapture", end);
  }
</script>

<div class="waves" bind:clientWidth={width}>
  <div class="row">
    <span class="tag a">A</span>
    <div class="lane drag" role="slider" tabindex="-1" aria-valuenow={t.startAtBeat} title={tr("planner.editor.dragStart")} onpointerdown={drag}>
      <canvas bind:this={waveA}></canvas>
      <canvas class="over" bind:this={overA}></canvas>
      {#if head >= 0 && head <= 100}<span class="head" style:left="{head}%"></span>{/if}
    </div>
  </div>
  <div class="row">
    <span class="tag b">B</span>
    <div class="lane">
      <canvas bind:this={waveB}></canvas>
      <canvas class="over" bind:this={overB}></canvas>
      {#if head >= 0 && head <= 100}<span class="head" style:left="{head}%"></span>{/if}
    </div>
  </div>
</div>

<style>
  .waves {
    display: flex;
    flex-direction: column;
    gap: 6px;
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
  .lane {
    position: relative;
    flex: 1;
    min-width: 0;
    height: 62px;
    border-radius: 6px;
    background: var(--surface-2);
    overflow: hidden;
  }
  .lane.drag {
    cursor: ew-resize;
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
  canvas {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    display: block;
  }
</style>
