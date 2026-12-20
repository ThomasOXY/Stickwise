<script lang="ts">
  import { t as tr } from "./i18n.svelte";
  import { fromY, lane as laneInfo, nextShape, snapBeat, toY, valueAt, valueLabel, type Lane, type MixPoint, type MixTransitionDoc } from "./mixMath";

  let {
    t,
    deck,
    lane,
    x0,
    x1,
    beat,
    height = 86,
    overlay = false,
    onchange,
  }: {
    t: MixTransitionDoc;
    deck: "a" | "b";
    lane: Lane;
    /** Beat window, relative to the transition start. */
    x0: number;
    x1: number;
    /** Play head. */
    beat: number;
    height?: number;
    /** Drawn over the tracks: no background, grid or play head of its own. */
    overlay?: boolean;
    /** New points; `done` when a gesture ends (save then). */
    onchange: (points: MixPoint[], done: boolean) => void;
  } = $props();

  const PAD = 6;
  let w = $state(600);
  const def = $derived(laneInfo(lane).def);
  const points = $derived((deck === "a" ? t.a : t.b)[lane] ?? []);
  const other = $derived((deck === "a" ? t.b : t.a)[lane] ?? []);
  const words = $derived({ kill: tr("planner.editor.kill"), off: tr("planner.editor.off") });

  const bx = (b: number) => ((b - x0) / (x1 - x0)) * w;
  const by = (v: number) => PAD + (1 - toY(lane, v)) * (height - 2 * PAD);

  function path(pts: MixPoint[]): string {
    const steps = Math.max(60, Math.round(w / 3));
    let d = "";
    for (let i = 0; i <= steps; i++) {
      const b = x0 + (i / steps) * (x1 - x0);
      d += `${i ? "L" : "M"}${bx(b).toFixed(1)},${by(valueAt(pts, b, def)).toFixed(1)}`;
    }
    return d;
  }

  /** Bar lines on A's grid; every 16th bar (a phrase) stronger. */
  const bars = $derived.by(() => {
    const out: { x: number; phrase: boolean }[] = [];
    for (let k = Math.ceil((t.startAtBeat + x0) / 4) * 4; k <= t.startAtBeat + x1; k += 4) {
      out.push({ x: bx(k - t.startAtBeat), phrase: k % 64 === 0 });
    }
    return out;
  });

  let svg: SVGSVGElement | undefined = $state();

  function at(e: MouseEvent, fine: boolean): { beat: number; value: number } {
    const r = svg!.getBoundingClientRect();
    const b = snapBeat(x0 + ((e.clientX - r.left) / r.width) * (x1 - x0), fine);
    const y = 1 - (e.clientY - r.top - PAD) / (height - 2 * PAD);
    return { beat: b, value: fromY(lane, y) };
  }

  function grab(e: PointerEvent, i: number) {
    e.stopPropagation();
    if (e.altKey) {
      onchange(points.filter((_, k) => k !== i), true);
      return;
    }
    const el = e.currentTarget as SVGElement;
    el.setPointerCapture(e.pointerId);
    let moved: MixPoint[] = points.map((p) => ({ ...p }));
    let changed = false;
    const move = (ev: PointerEvent) => {
      const p = at(ev, ev.shiftKey);
      const lo = moved[i - 1]?.beat ?? -Infinity;
      const hi = moved[i + 1]?.beat ?? Infinity;
      const beat = Math.min(hi, Math.max(lo, p.beat));
      if (beat === moved[i].beat && p.value === moved[i].value) return;
      moved = moved.map((q, k) => (k === i ? { ...q, beat, value: p.value } : q));
      changed = true;
      onchange(moved, false);
    };
    // A click that does not move the point changes nothing (no edit, no save).
    const end = () => {
      el.removeEventListener("pointermove", move);
      el.removeEventListener("pointerup", end);
      el.removeEventListener("pointercancel", end);
      el.removeEventListener("lostpointercapture", end);
      if (changed) onchange(moved, true);
      changed = false;
    };
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerup", end);
    el.addEventListener("pointercancel", end);
    el.addEventListener("lostpointercapture", end);
  }

  function reshape(e: MouseEvent, i: number) {
    e.stopPropagation();
    onchange(points.map((p, k) => (k === i ? { ...p, shape: nextShape(p.shape) } : p)), true);
  }

  function add(e: MouseEvent) {
    const p = at(e, e.shiftKey);
    const next = [...points.map((q) => ({ ...q })), { beat: p.beat, value: p.value, shape: "linear" as const }];
    next.sort((m, n) => m.beat - n.beat);
    onchange(next, true);
  }

  const head = $derived(bx(beat));

  /** Value guides: the lane's top, its neutral line and its bottom. */
  const scale = $derived.by(() => {
    const eq = lane === "low" || lane === "mid" || lane === "high";
    if (eq) return [{ v: 6, label: "+6" }, { v: 0, label: "0 dB", neutral: true }, { v: -26, label: words.kill }];
    if (lane === "filter") return [{ v: 1, label: "HP" }, { v: 0, label: words.off, neutral: true }, { v: -1, label: "LP" }];
    return [{ v: 1, label: "100 %" }, { v: 0, label: "0 %" }];
  });
  const fill = $derived(`${path(points)} L${w.toFixed(1)},${height} L0,${height} Z`);
</script>

<div class="lane" class:overlay bind:clientWidth={w} style:height="{height}px">
  <svg bind:this={svg} width={w} {height} ondblclick={add} role="application" aria-label={tr(`planner.editor.lanes.${lane}`)}>
    <rect x="0" y="0" width={w} {height} fill="transparent" />
    {#if !overlay}
      {#each bars as g, i (i)}
        <line x1={g.x} x2={g.x} y1="0" y2={height} class:phrase={g.phrase} />
      {/each}
    {/if}
    {#if !overlay}
      {#each scale as g (g.label)}
        <line class="guide" class:neutral={g.neutral} x1="0" x2={w} y1={by(g.v)} y2={by(g.v)} />
        <text class="scale" x="6" y={Math.min(height - 3, Math.max(10, by(g.v) - 3))}>{g.label}</text>
      {/each}
      <path d={fill} class="fill {deck}" />
    {/if}
    <path d={path(other)} class="other {deck === 'a' ? 'b' : 'a'}" />
    <path d={path(points)} class="own {deck}" />
    {#each points as p, i (i)}
      <circle
        cx={bx(p.beat)}
        cy={by(p.value)}
        r={overlay ? 4.5 : 5.5}
        class={deck}
        role="button"
        tabindex="-1"
        onpointerdown={(e) => grab(e, i)}
        ondblclick={(e) => reshape(e, i)}
      >
        <title>{tr("planner.editor.point", { lane: tr(`planner.editor.lanes.${lane}`), deck: deck.toUpperCase(), beat: p.beat, value: valueLabel(lane, p.value, words) })}</title>
      </circle>
    {/each}
    {#if !overlay && head >= 0 && head <= w}
      <line class="head" x1={head} x2={head} y1="0" y2={height} />
    {/if}
  </svg>
</div>

<style>
  .lane {
    position: relative;
    flex: 1;
    min-width: 0;
    border-radius: 8px;
    background: var(--surface-2);
    overflow: hidden;
  }
  .lane.overlay {
    background: color-mix(in srgb, var(--bg) 35%, transparent);
    border-radius: 0;
    overflow: visible;
  }
  .lane.overlay path.own {
    stroke-width: 2.5;
    filter: drop-shadow(0 0 2px rgb(0 0 0 / 0.9));
  }
  svg {
    display: block;
    overflow: visible;
  }
  line {
    stroke: rgb(255 255 255 / 0.05);
  }
  line.phrase {
    stroke: rgb(255 255 255 / 0.2);
  }
  line.head {
    stroke: var(--accent);
    stroke-width: 2;
  }
  path {
    fill: none;
  }
  path.own {
    stroke-width: 2.5;
  }
  path.fill {
    stroke: none;
    opacity: 0.14;
  }
  path.fill.a {
    fill: var(--accent);
  }
  path.fill.b {
    fill: var(--hc-f);
  }
  line.guide {
    stroke: rgb(255 255 255 / 0.06);
    stroke-dasharray: 2 4;
  }
  line.guide.neutral {
    stroke: rgb(255 255 255 / 0.16);
  }
  text.scale {
    fill: var(--text-3);
    font: 600 9.5px var(--font-readout);
    pointer-events: none;
  }
  path.other {
    stroke-width: 1.4;
    opacity: 0.3;
  }
  .a {
    stroke: var(--accent);
  }
  .b {
    stroke: var(--hc-f);
  }
  circle {
    fill: var(--bg);
    stroke-width: 2.5;
    cursor: grab;
    transition: r 0.08s;
  }
  circle:hover {
    r: 7.5;
  }
  circle:active {
    cursor: grabbing;
  }
</style>
