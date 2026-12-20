<script lang="ts">
  import { untrack } from "svelte";
  import CurveLane from "./CurveLane.svelte";
  import { time } from "./format";
  import { t } from "./i18n.svelte";
  import type { MixEditor } from "./mixEditor.svelte";
  import { snapBar, valueAt, type MixPoint } from "./mixMath";
  import { clampView, follow, rowOf, toSecs, toX, trackTime, zoomAt, type View } from "./studioMath";
  import { DETAIL_RATE, paintRegion } from "./waveform";

  let {
    ed,
    view = $bindable(),
    width = $bindable(0),
    maxPxPerSec,
  }: {
    ed: MixEditor;
    view: View;
    /** Width of the arrangement (px), for the toolbar's zoom. */
    width?: number;
    maxPxPerSec: number;
  } = $props();

  const RULER = 24;
  const GAP = 6;
  const CHIP = 18;
  let height = $state(300);
  const ROW = $derived(Math.max(90, Math.floor((height - RULER - GAP) / 2)));
  const rowY = (r: number) => RULER + r * (ROW + GAP);

  const data = $derived(ed.data);
  const tl = $derived(data?.timeline);
  const total = $derived(tl?.total ?? 1);
  const span = $derived(ed.span);

  /** While a track is dragged: it and every track after it move by this many px. */
  let shift = $state<{ track: number; px: number } | null>(null);
  const offset = (track: number) => (shift && track >= shift.track ? shift.px : 0);

  const visible = $derived(
    tl ? tl.segments.filter((s) => toX(view, s.setEnd) + offset(s.track) > 0 && toX(view, s.setStart) + offset(s.track) < width) : [],
  );

  $effect(() => {
    for (const s of visible) {
      const id = data?.doc.tracks[s.track]?.id;
      if (id != null) ed.ensureDetail(id);
    }
  });

  // ---- drawing the waveforms ----
  let canvas: HTMLCanvasElement | undefined = $state();
  let image: ImageData | null = null;

  /** Beat of the selected transition at set time `secs`. */
  const beatAt = (secs: number) => (span ? (secs - span[0]) / ed.beatSecs : 0);

  function draw() {
    if (!canvas || !data || !tl || width <= 0) return;
    const dpr = window.devicePixelRatio || 1;
    const W = Math.round(width * dpr);
    const H = Math.round(height * dpr);
    if (canvas.width !== W) canvas.width = W;
    if (canvas.height !== H) canvas.height = H;
    const ctx = canvas.getContext("2d")!;
    if (!image || image.width !== W || image.height !== H) image = ctx.createImageData(W, H);
    const px = new Uint32Array(image.data.buffer);
    px.fill(0);
    const tr = ed.transition;
    for (const s of visible) {
      const track = data.doc.tracks[s.track];
      const w = track ? ed.details[track.id] : null;
      if (!w) continue;
      const off = offset(s.track);
      const left = toX(view, s.setStart) + off;
      const right = toX(view, s.setEnd) + off;
      const xa = Math.max(0, Math.round(left * dpr));
      const xb = Math.min(W, Math.round(right * dpr));
      if (xb <= xa) continue;
      const secsAt = (x: number) => toSecs(view, x / dpr - off);
      const y0 = Math.round((rowY(rowOf(s.track)) + CHIP) * dpr);
      const h = Math.round((ROW - CHIP - 2) * dpr);
      // Inside the selected transition the deck's volume curve darkens it.
      const curve = tr && s.track === ed.sel ? tr.a.volume : tr && s.track === ed.sel + 1 ? tr.b.volume : null;
      const shade = curve ? (x: number) => 0.25 + 0.75 * valueAt(curve, beatAt(secsAt(x)), 1) : undefined;
      paintRegion(px, W, w, DETAIL_RATE, trackTime(s, secsAt(xa)), trackTime(s, secsAt(xb)), xa, xb, y0, h, shade);
    }
    ctx.putImageData(image, 0, 0);
  }

  $effect(() => {
    void [view.start, view.pxPerSec, width, height, data, ed.details, ed.transition, ed.sel, shift];
    draw();
  });

  // ---- ruler ----
  const ticks = $derived.by(() => {
    const steps = [1, 2, 5, 10, 15, 30, 60, 120, 300, 600];
    const step = steps.find((s) => s * view.pxPerSec >= 70) ?? 600;
    const out: number[] = [];
    const end = toSecs(view, width);
    for (let s = Math.ceil(view.start / step) * step; s <= end; s += step) out.push(s);
    return out;
  });

  // ---- following the play head ----
  $effect(() => {
    const head = ed.position;
    if (!ed.playing || width <= 0) return;
    untrack(() => {
      const next = follow(view, head, width);
      if (next !== view) view = clampView(next, width, total, maxPxPerSec);
    });
  });

  // ---- navigation ----
  let root: HTMLDivElement | undefined = $state();
  $effect(() => {
    if (!root) return;
    const el = root;
    const wheel = (e: WheelEvent) => {
      e.preventDefault();
      const r = el.getBoundingClientRect();
      if (e.ctrlKey || e.metaKey) {
        view = zoomAt(view, e.clientX - r.left, Math.exp(-e.deltaY * 0.01), width, total, maxPxPerSec);
      } else {
        const d = Math.abs(e.deltaX) > Math.abs(e.deltaY) ? e.deltaX : e.deltaY;
        view = clampView({ ...view, start: view.start + d / view.pxPerSec }, width, total, maxPxPerSec);
      }
    };
    el.addEventListener("wheel", wheel, { passive: false });
    return () => el.removeEventListener("wheel", wheel);
  });

  /** The transition a click at (secs, row) means. */
  function transitionAt(secs: number, y: number): number | null {
    if (!tl) return null;
    const hit = tl.transitions.findIndex(([s, e]) => secs >= s && secs <= e);
    if (hit >= 0) return hit;
    const row = y < rowY(1) ? 0 : 1;
    const seg = tl.segments.find((s) => rowOf(s.track) === row && secs >= s.setStart && secs < s.setEnd);
    if (!seg) return null;
    const n = tl.transitions.length;
    if (seg.track > 0 && (secs < (seg.setStart + seg.setEnd) / 2 || seg.track >= n)) return seg.track - 1;
    return seg.track < n ? seg.track : null;
  }

  function insideCurves(e: Event) {
    return (e.target as HTMLElement)?.closest?.(".curves") != null;
  }

  // Drag empty space to pan; a click selects and moves the play head.
  function down(e: PointerEvent) {
    if (e.button !== 0 || insideCurves(e) && (e.target as Element).tagName === "circle") return;
    const el = e.currentTarget as HTMLElement;
    const r = el.getBoundingClientRect();
    const x0 = e.clientX;
    const from = view.start;
    let panned = false;
    el.setPointerCapture(e.pointerId);
    const move = (ev: PointerEvent) => {
      const dx = ev.clientX - x0;
      if (!panned && Math.abs(dx) < 4) return;
      panned = true;
      view = clampView({ ...view, start: from - dx / view.pxPerSec }, width, total, maxPxPerSec);
    };
    const up = (ev: PointerEvent) => {
      el.removeEventListener("pointermove", move);
      el.removeEventListener("pointerup", up);
      el.removeEventListener("pointercancel", up);
      if (panned || ev.type === "pointercancel") return;
      const x = ev.clientX - r.left;
      const y = ev.clientY - r.top;
      const secs = Math.max(0, Math.min(total, toSecs(view, x)));
      if (y >= RULER && !insideCurves(ev)) {
        const k = transitionAt(secs, y);
        if (k != null) ed.select(k);
      }
      ed.seek(secs);
    };
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerup", up);
    el.addEventListener("pointercancel", up);
  }

  function dbl(e: MouseEvent) {
    if (insideCurves(e)) return;
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    ed.playFrom(Math.max(0, Math.min(total, toSecs(view, e.clientX - r.left))));
  }

  // Drag a track by its title: the start of its incoming transition moves (bars; Shift = phrase).
  function dragTrack(e: PointerEvent, track: number) {
    e.stopPropagation();
    if (e.button !== 0 || track === 0 || !data || !tl) return; // the first track has nothing to move
    const k = track - 1;
    ed.select(k);
    const el = e.currentTarget as HTMLElement;
    el.setPointerCapture(e.pointerId);
    const x0 = e.clientX;
    const from = data.doc.transitions[k].startAtBeat;
    const beatSecs = 60 / (tl.setBpm[k] || 120);
    let last = from;
    let sent = false;
    const move = (ev: PointerEvent) => {
      const beats = (ev.clientX - x0) / view.pxPerSec / beatSecs;
      const next = snapBar((from + beats) / 4, ev.shiftKey) * 4;
      if (next === last) return;
      const applied = ed.editAt(k, (x) => {
        x.startAtBeat = next;
      }, { save: false, record: !sent });
      if (!applied) return;
      last = next;
      sent = true;
      shift = { track, px: (next - from) * beatSecs * view.pxPerSec };
    };
    const end = () => {
      el.removeEventListener("pointermove", move);
      el.removeEventListener("pointerup", end);
      el.removeEventListener("pointercancel", end);
      el.removeEventListener("lostpointercapture", end);
      if (sent) {
        ed.editAt(k, (x) => {
          x.startAtBeat = last;
        }, { save: true, record: false });
        sent = false;
      }
    };
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerup", end);
    el.addEventListener("pointercancel", end);
    el.addEventListener("lostpointercapture", end);
  }
  // A new timeline from the library replaces the dragged preview.
  $effect(() => {
    void tl;
    shift = null;
  });

  // ---- curves of the selected transition, in place ----
  let curveDrag = false;
  function curveChange(deck: "a" | "b", points: MixPoint[], done: boolean) {
    const lane = ed.lane;
    const applied = ed.edit((x) => {
      (deck === "a" ? x.a : x.b)[lane] = points;
    }, { save: done, record: !curveDrag });
    curveDrag = done ? false : curveDrag || applied;
  }
  // The beat window freezes during a curve drag so the scale stays under the pointer.
  let win = $state({ x0: -32, x1: 96 });
  $effect(() => {
    const w = ed.window;
    if (!curveDrag) win = w;
  });
  const curveBox = $derived.by(() => {
    if (!span || !ed.transition) return null;
    const left = toX(view, span[0] + win.x0 * ed.beatSecs);
    const w = (win.x1 - win.x0) * ed.beatSecs * view.pxPerSec;
    return w > 60 ? { left, w } : null;
  });
</script>

<div class="arr" bind:this={root} bind:clientWidth={width} bind:clientHeight={height} onpointerdown={down} ondblclick={dbl} role="application" aria-label={t("planner.studio.arrangement")}>
  <canvas bind:this={canvas}></canvas>

  <div class="ruler" style:height="{RULER}px">
    {#each ticks as s (s)}
      <span class="tick" style:left="{toX(view, s)}px"><i></i>{time(s)}</span>
    {/each}
  </div>

  {#if tl && data}
    {#each tl.transitions as [s, e], i (i)}
      {@const x = toX(view, s) + offset(i + 1)}
      {#if x < width && toX(view, e) + offset(i) > 0}
        <span
          class="overlap"
          class:sel={i === ed.sel}
          class:edited={data.doc.transitions[i]?.edited}
          class:warn={data.doc.transitions[i]?.tempoMode === "native"}
          style:left="{x}px"
          style:width="{Math.max(2, (e - s) * view.pxPerSec + offset(i) - offset(i + 1))}px"
          style:top="{RULER}px"
          style:height="{2 * ROW + GAP}px"
        ></span>
      {/if}
    {/each}

    {#each visible as s (s.track)}
      {@const left = toX(view, s.setStart) + offset(s.track)}
      {@const w = (s.setEnd - s.setStart) * view.pxPerSec}
      <div
        class="block"
        class:sel={s.track === ed.sel || s.track === ed.sel + 1}
        class:a={s.track === ed.sel}
        class:b={s.track === ed.sel + 1}
        class:nowave={!ed.details[data.doc.tracks[s.track]?.id]}
        style:left="{left}px"
        style:width="{w}px"
        style:top="{rowY(rowOf(s.track))}px"
        style:height="{ROW}px"
      >
        <button
          class="chip"
          class:fixed={s.track === 0}
          style:height="{CHIP}px"
          title={s.track === 0 ? data.doc.tracks[s.track]?.title : t("planner.studio.dragTrack")}
          onpointerdown={(e) => dragTrack(e, s.track)}
        >
          <b>{s.track + 1}</b> {data.doc.tracks[s.track]?.title}
        </button>
      </div>
    {/each}

    {#if curveBox && ed.transition}
      {#each ["a", "b"] as const as deck (deck)}
        {@const track = deck === "a" ? ed.sel : ed.sel + 1}
        <div
          class="curves"
          style:left="{curveBox.left + offset(track)}px"
          style:width="{curveBox.w}px"
          style:top="{rowY(rowOf(track)) + CHIP}px"
          style:height="{ROW - CHIP - 2}px"
        >
          <CurveLane
            t={ed.transition}
            {deck}
            lane={ed.lane}
            x0={win.x0}
            x1={win.x1}
            beat={ed.beat}
            height={ROW - CHIP - 2}
            overlay
            onchange={(p, done) => curveChange(deck, p, done)}
          />
        </div>
      {/each}
    {/if}

    {@const head = toX(view, ed.position)}
    {#if head >= 0 && head <= width}
      <span class="head" style:left="{head}px"></span>
    {/if}
  {/if}
</div>

<style>
  .arr {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow: hidden;
    background: var(--surface-1);
    border-radius: 10px;
    cursor: grab;
    touch-action: none;
  }
  .arr:active {
    cursor: grabbing;
  }
  canvas {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    pointer-events: none;
  }
  .ruler {
    position: absolute;
    left: 0;
    right: 0;
    top: 0;
    border-bottom: 1px solid var(--border);
    cursor: pointer;
  }
  .tick {
    position: absolute;
    top: 4px;
    font: 600 11px var(--font-readout);
    color: var(--text-3);
    padding-left: 4px;
    white-space: nowrap;
  }
  .tick i {
    position: absolute;
    left: 0;
    top: -4px;
    width: 1px;
    height: 24px;
    background: var(--border);
  }
  .overlap {
    position: absolute;
    background: color-mix(in srgb, var(--accent) 7%, transparent);
    pointer-events: none;
  }
  .overlap.warn {
    background: color-mix(in srgb, var(--warning) 10%, transparent);
  }
  .overlap.sel {
    background: color-mix(in srgb, var(--accent) 12%, transparent);
    box-shadow: inset 1px 0 0 var(--accent), inset -1px 0 0 var(--accent);
  }
  .overlap.edited::after {
    content: "";
    position: absolute;
    top: 4px;
    right: 4px;
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--accent);
  }
  .block {
    position: absolute;
    border-radius: 6px;
    box-shadow: inset 0 0 0 1px var(--border);
    pointer-events: none;
  }
  .block.nowave {
    background: color-mix(in srgb, var(--text-2) 10%, transparent);
  }
  .block.a {
    box-shadow: inset 0 0 0 1px var(--accent);
  }
  .block.b {
    box-shadow: inset 0 0 0 1px var(--hc-f);
  }
  .chip {
    pointer-events: auto;
    position: sticky;
    left: 0;
    display: flex;
    align-items: center;
    gap: 6px;
    max-width: 100%;
    padding: 0 8px;
    border: 0;
    border-radius: 6px 6px 0 0;
    background: color-mix(in srgb, var(--surface-3) 85%, transparent);
    color: var(--text-2);
    font-size: 11px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    cursor: ew-resize;
  }
  .chip.fixed {
    cursor: default;
  }
  .chip b {
    color: var(--text);
  }
  .block.a .chip b {
    color: var(--accent);
  }
  .block.b .chip b {
    color: var(--hc-f);
  }
  .curves {
    position: absolute;
    display: flex;
    cursor: crosshair;
  }
  .head {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 2px;
    margin-left: -1px;
    background: var(--accent);
    pointer-events: none;
    box-shadow: 0 0 6px rgb(242 163 58 / 0.6);
  }
</style>
