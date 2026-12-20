<script lang="ts">
  import { untrack } from "svelte";
  import { keyColor, time } from "./format";
  import { app } from "./state.svelte";
  import { t, type Key } from "./i18n.svelte";
  import type { MixEditor } from "./mixEditor.svelte";
  import { snapBar, valueAt } from "./mixMath";
  import { clampView, follow, rowOf, toSecs, toX, trackTime, zoomAt, type View } from "./studioMath";
  import { DETAIL_RATE, paintRegion } from "./waveform";

  let {
    ed,
    view = $bindable(),
    width = $bindable(0),
    maxPxPerSec,
    onfocus,
    focusX = $bindable(null),
  }: {
    ed: MixEditor;
    view: View;
    /** Width of the arrangement (px), for the toolbar's zoom. */
    width?: number;
    maxPxPerSec: number;
    /** Zoom to the selected transition. */
    onfocus: () => void;
    /** Where the selected transition sits (px from the arrangement's left edge, gutter included), for the focus wedge. */
    focusX?: [number, number] | null;
  } = $props();

  const GUTTER = 72;
  const TIMES = 22;
  const LABELS = 20;
  const RULER = TIMES + LABELS;
  const GAP = 4;
  const CHIP = 16;
  const ROW = $derived(ed.rowHeight);
  const rowY = (r: number) => RULER + r * (ROW + GAP);
  const height = $derived(RULER + 2 * ROW + GAP + 4);

  const data = $derived(ed.data);
  const tl = $derived(data?.timeline);
  const total = $derived(tl?.total ?? 1);
  const span = $derived(ed.span);

  /** While a track is dragged: it and every track after it move by this many seconds. */
  let shift = $state<{ track: number; secs: number } | null>(null);
  /** Pixels a track (and the transition into it) is moved by the drag preview. */
  const offset = (track: number) => (shift && track >= shift.track ? shift.secs * view.pxPerSec : 0);

  const visible = $derived(
    tl ? tl.segments.filter((s) => toX(view, s.setEnd) + offset(s.track + 1) > 0 && toX(view, s.setStart) + offset(s.track) < width) : [],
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
      const w = ed.wave(data.doc.tracks[s.track]?.id);
      if (!w) continue;
      const off = offset(s.track);
      const left = toX(view, s.setStart) + off;
      const right = toX(view, s.setEnd) + offset(s.track + 1);
      const xa = Math.max(0, Math.round(left * dpr));
      const xb = Math.min(W, Math.round(right * dpr));
      if (xb <= xa) continue;
      const secsAt = (x: number) => toSecs(view, x / dpr - off);
      const y0 = Math.round((rowY(rowOf(s.track)) + CHIP + 1) * dpr);
      const h = Math.round((ROW - CHIP - 3) * dpr);
      // Inside the selected transition the deck's volume curve darkens it.
      const curve = tr && s.track === ed.sel ? tr.a.volume : tr && s.track === ed.sel + 1 ? tr.b.volume : null;
      // The selected transition's tracks are bright (darker where turned down); the rest of the set stays quiet.
      const shade = curve ? (x: number) => 0.3 + 0.7 * valueAt(curve, beatAt(secsAt(x)), 1) : () => 0.42;
      paintRegion(px, W, w, DETAIL_RATE, trackTime(s, secsAt(xa)), trackTime(s, secsAt(xb)), xa, xb, y0, h, shade);
    }
    ctx.putImageData(image, 0, 0);
  }

  $effect(() => {
    void [view.start, view.pxPerSec, width, height, data, ed.details, ed.waveStyle, ROW, ed.transition, ed.sel, shift];
    draw();
  });

  // ---- ruler ----
  /** Bar lines on the set's grid around the selected transition, when there is room. */
  const bars = $derived.by(() => {
    const s = span;
    const barPx = 4 * ed.beatSecs * view.pxPerSec;
    if (!s || barPx < 8) return [] as { x: number; phrase: boolean }[];
    const every = barPx < 16 ? 4 : 1;
    const out: { x: number; phrase: boolean }[] = [];
    const first = Math.ceil((view.start - s[0]) / (4 * ed.beatSecs) / every) * every;
    for (let k = first; ; k += every) {
      const x = toX(view, s[0] + k * 4 * ed.beatSecs);
      if (x > width || out.length > 600) break;
      out.push({ x, phrase: ((k % 16) + 16) % 16 === 0 });
    }
    return out;
  });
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


  // Drag empty space to pan; a click selects and moves the play head.
  function down(e: PointerEvent) {
    if (e.button !== 0) return;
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
      if (y >= RULER) {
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
      shift = { track, secs: (next - from) * beatSecs };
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
        // The new timeline normally replaces the preview; if the save fails, drop it anyway.
        setTimeout(() => (shift = null), 2500);
      } else shift = null;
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

  // ---- the selected transition's place, for the focus wedge ----
  $effect(() => {
    const sp = tl?.transitions[ed.sel];
    const clamp = (x: number) => Math.min(GUTTER + width, Math.max(GUTTER, x));
    focusX = sp ? [clamp(GUTTER + toX(view, sp[0]) + offset(ed.sel + 1)), clamp(GUTTER + toX(view, sp[1]) + offset(ed.sel + 1))] : null;
  });
</script>

<div class="wrap" style:height="{height}px">
  <div class="gutter" style:width="{GUTTER}px">
    <span class="tag a" style:top="{rowY(0)}px" style:height="{ROW}px"><b>A</b></span>
    <span class="tag b" style:top="{rowY(1)}px" style:height="{ROW}px"><b>B</b></span>
  </div>
  <div class="arr" bind:this={root} bind:clientWidth={width} onpointerdown={down} ondblclick={dbl} role="application" aria-label={t("planner.studio.arrangement")}>
    {#each [0, 1] as r (r)}
      <div class="rowbg" style:top="{rowY(r)}px" style:height="{ROW}px"></div>
    {/each}
    <canvas bind:this={canvas}></canvas>

    <div class="ruler" style:height="{TIMES}px">
      {#each bars as g, i (i)}
        <span class="bar" class:phrase={g.phrase} style:left="{g.x}px"></span>
      {/each}
      {#each ticks as s (s)}
        <span class="tick" style:left="{toX(view, s)}px">{time(s)}</span>
      {/each}
    </div>

    {#if tl && data}
      {#each tl.transitions as [s, e], i (i)}
        {@const x = toX(view, s) + offset(i + 1)}
        {@const w = Math.max(2, (e - s) * view.pxPerSec)}
        {@const tr = data.doc.transitions[i]}
        {#if x < width && x + w > 0}
          <span
            class="overlap"
            class:sel={i === ed.sel}
            class:warn={tr?.tempoMode === "native"}
            style:left="{x}px"
            style:width="{w}px"
            style:top="{RULER}px"
            style:height="{2 * ROW + GAP}px"
          ></span>
          <button
            class="tlabel"
            class:sel={i === ed.sel}
            class:edited={tr?.edited}
            class:warn={tr?.tempoMode === "native"}
            style:left="{x + w / 2}px"
            style:top="{TIMES + 2}px"
            onpointerdown={(ev) => ev.stopPropagation()}
            onclick={() => {
              ed.select(i);
              onfocus();
            }}
            title={t(`planner.editor.techniques.${tr?.technique ?? "long-blend"}` as Key)}
          >
            {#if tr?.tempoMode === "native"}⚠ {:else if tr?.edited}● {/if}{t(`planner.studio.short.${tr?.technique ?? "long-blend"}` as Key)}{tr?.technique === "long-blend" ? ` ${tr.bars}` : ""}
          </button>
        {/if}
      {/each}

      {#each visible as s (s.track)}
        {@const left = toX(view, s.setStart) + offset(s.track)}
        {@const w = (s.setEnd - s.setStart) * view.pxPerSec + offset(s.track + 1) - offset(s.track)}
        {@const track = data.doc.tracks[s.track]}
        {@const key = app.trackById.get(track?.id ?? -1)?.key ?? ""}
        <div
          class="block"
          class:a={s.track === ed.sel}
          class:b={s.track === ed.sel + 1}
          class:quiet={s.track !== ed.sel && s.track !== ed.sel + 1}
          class:nowave={!ed.wave(track?.id)}
          style:left="{left}px"
          style:width="{w}px"
          style:top="{rowY(rowOf(s.track))}px"
          style:height="{ROW}px"
        >
          <button
            class="chip"
            class:fixed={s.track === 0}
            style:height="{CHIP}px"
            style:left="{Math.max(0, -left)}px"
            title={s.track === 0 ? track?.title : t("planner.studio.dragTrack")}
            onpointerdown={(e) => dragTrack(e, s.track)}
          >
            <b>{s.track + 1}</b>
            <span class="title">{track?.title}</span>
            {#if key}<span class="meta">{key}</span>{/if}
            {#if track?.bpm}<span class="meta">· {track.bpm.toFixed(1)}</span>{/if}
          </button>
        </div>
      {/each}

      {@const head = toX(view, ed.position)}
      {#if head >= 0 && head <= width}
        <span class="head" style:left="{head}px"><i></i></span>
      {/if}
    {/if}
  </div>
</div>

<style>
  .wrap {
    flex: none;
    display: flex;
    background: var(--bg);
  }
  .gutter {
    position: relative;
    flex: none;
  }
  .tag {
    position: absolute;
    left: 10px;
    right: 0;
    display: flex;
    align-items: center;
    padding-left: 14px;
    border-left: 3px solid var(--accent);
    box-sizing: border-box;
  }
  .tag b {
    font: 700 16px var(--font-readout);
    color: var(--accent);
  }
  .tag.b {
    border-left-color: var(--hc-f);
  }
  .tag.b b {
    color: var(--hc-f);
  }
  .block.quiet .chip {
    opacity: 0.6;
  }
  .tlabel.edited {
    color: var(--text);
  }
  .tlabel.warn {
    color: var(--warning);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--warning) 50%, transparent);
    background: var(--warning-soft);
  }
  .arr {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow: hidden;
    background: linear-gradient(180deg, #101115, #0c0d10);
    border-radius: 12px;
    box-shadow: inset 0 0 0 1px var(--hairline);
    cursor: grab;
    touch-action: none;
  }
  .arr:active {
    cursor: grabbing;
  }
  .rowbg,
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
    background: rgb(0 0 0 / 0.25);
    border-bottom: 1px solid var(--border);
    cursor: pointer;
  }
  .bar {
    position: absolute;
    bottom: 0;
    width: 1px;
    height: 5px;
    background: rgb(255 255 255 / 0.18);
  }
  .bar.phrase {
    height: 10px;
    background: rgb(255 255 255 / 0.45);
  }
  .tick {
    position: absolute;
    top: 3px;
    font: 600 11px var(--font-readout);
    color: var(--text-3);
    padding-left: 4px;
    white-space: nowrap;
    border-left: 1px solid var(--border);
    line-height: 13px;
  }
  .overlap {
    position: absolute;
    background: color-mix(in srgb, var(--accent) 6%, transparent);
    pointer-events: none;
  }
  .overlap.warn {
    background: color-mix(in srgb, var(--warning) 9%, transparent);
  }
  .overlap.sel {
    background: color-mix(in srgb, var(--accent) 12%, transparent);
    box-shadow: inset 2px 0 0 var(--accent), inset -2px 0 0 var(--accent);
  }
  .tlabel {
    position: absolute;
    top: 14px;
    height: 15px;
    padding: 0 6px;
    border: 0;
    border-radius: 4px;
    background: var(--surface-3);
    color: var(--text-2);
    font-size: 10px;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    cursor: pointer;
  }
  .tlabel.sel {
    background: var(--accent);
    color: var(--on-accent);
  }
  .block {
    position: absolute;
    border-radius: 6px;
    background: rgb(255 255 255 / 0.025);
    box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.07);
    pointer-events: none;
    overflow: hidden;
  }
  .block.nowave {
    background: repeating-linear-gradient(135deg, rgb(255 255 255 / 0.04) 0 6px, transparent 6px 12px);
  }
  .block.a {
    box-shadow: inset 0 0 0 1.5px var(--accent);
  }
  .block.b {
    box-shadow: inset 0 0 0 1.5px var(--hc-f);
  }
  .chip {
    pointer-events: auto;
    position: absolute;
    top: 0;
    display: flex;
    align-items: center;
    gap: 6px;
    max-width: 100%;
    padding: 0 8px;
    border: 0;
    border-radius: 6px 6px 0 0;
    background: rgb(0 0 0 / 0.35);
    color: var(--text-2);
    font-size: 11px;
    white-space: nowrap;
    overflow: hidden;
    cursor: ew-resize;
  }
  .chip.fixed {
    cursor: default;
  }
  .chip b {
    color: var(--text);
    font: 700 12px var(--font-readout);
  }
  .chip .title {
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--text);
  }
  .chip .meta {
    font: 600 11px var(--font-readout);
    color: var(--text-3);
  }
  .block.a .chip b {
    color: var(--accent);
  }
  .block.b .chip b {
    color: var(--hc-f);
  }
  .head {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 2px;
    margin-left: -1px;
    background: var(--accent);
    pointer-events: none;
    box-shadow: 0 0 8px rgb(242 163 58 / 0.55);
  }
  .head i {
    position: absolute;
    top: 0;
    left: -5px;
    border-left: 6px solid transparent;
    border-right: 6px solid transparent;
    border-top: 8px solid var(--accent);
  }
</style>
