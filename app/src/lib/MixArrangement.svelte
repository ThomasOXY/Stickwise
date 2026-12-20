<script lang="ts">
  import { untrack } from "svelte";
  import CurveLane from "./CurveLane.svelte";
  import { keyColor, time } from "./format";
  import { app } from "./state.svelte";
  import { t, type Key } from "./i18n.svelte";
  import type { MixEditor } from "./mixEditor.svelte";
  import { LANES, snapBar, valueAt, type MixPoint } from "./mixMath";
  import { clampView, follow, rowOf, toSecs, toX, trackTime, zoomAt, type View } from "./studioMath";
  import { DETAIL_RATE, paintRegion } from "./waveform";

  let {
    ed,
    view = $bindable(),
    width = $bindable(0),
    maxPxPerSec,
    onfocus,
  }: {
    ed: MixEditor;
    view: View;
    /** Width of the arrangement (px), for the toolbar's zoom. */
    width?: number;
    maxPxPerSec: number;
    /** Zoom to the selected transition. */
    onfocus: () => void;
  } = $props();

  const RULER = 30;
  const GAP = 4;
  const CHIP = 16;
  const SPLIT = 32; // between the tracks and the automation lanes (with the knob picker)
  let height = $state(400);
  const ROW = $derived(ed.rowHeight);
  const rowY = (r: number) => RULER + r * (ROW + GAP);
  /** The automation lanes (A, B) fill what the tracks leave. */
  const lanesTop = $derived(RULER + 2 * ROW + GAP + SPLIT);
  const laneH = $derived(Math.max(64, Math.floor((height - lanesTop - GAP - 6) / 2)));
  const laneY = (i: number) => lanesTop + i * (laneH + GAP);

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
      const w = ed.wave(data.doc.tracks[s.track]?.id);
      if (!w) continue;
      const off = offset(s.track);
      const left = toX(view, s.setStart) + off;
      const right = toX(view, s.setEnd) + off;
      const xa = Math.max(0, Math.round(left * dpr));
      const xb = Math.min(W, Math.round(right * dpr));
      if (xb <= xa) continue;
      const secsAt = (x: number) => toSecs(view, x / dpr - off);
      const y0 = Math.round((rowY(rowOf(s.track)) + CHIP + 1) * dpr);
      const h = Math.round((ROW - CHIP - 3) * dpr);
      // Inside the selected transition the deck's volume curve darkens it.
      const curve = tr && s.track === ed.sel ? tr.a.volume : tr && s.track === ed.sel + 1 ? tr.b.volume : null;
      const shade = curve ? (x: number) => 0.25 + 0.75 * valueAt(curve, beatAt(secsAt(x)), 1) : undefined;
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
      if (y >= RULER && y < lanesTop && !insideCurves(ev)) {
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
    return w > 80 ? { left, w } : null;
  });
</script>

<div class="arr" bind:this={root} bind:clientWidth={width} bind:clientHeight={height} onpointerdown={down} ondblclick={dbl} role="application" aria-label={t("planner.studio.arrangement")}>
  <!-- deck rows and automation lanes backgrounds -->
  {#each [0, 1] as r (r)}
    <div class="rowbg" style:top="{rowY(r)}px" style:height="{ROW}px"></div>
    <div class="lanebg" style:top="{laneY(r)}px" style:height="{laneH}px"></div>
  {/each}
  <canvas bind:this={canvas}></canvas>

  <div class="ruler" style:height="{RULER}px">
    {#each bars as g, i (i)}
      <span class="bar" class:phrase={g.phrase} style:left="{g.x}px"></span>
    {/each}
    {#each ticks as s (s)}
      <span class="tick" style:left="{toX(view, s)}px">{time(s)}</span>
    {/each}
  </div>

  {#if tl && data}
    {#each bars as g, i (i)}
      {#if g.phrase}<span class="phraseline" style:left="{g.x}px" style:top="{RULER}px" style:height="{2 * ROW + GAP}px"></span>{/if}
    {/each}

    {#each tl.transitions as [s, e], i (i)}
      {@const x = toX(view, s) + offset(i + 1)}
      {@const w = Math.max(2, (e - s) * view.pxPerSec + offset(i) - offset(i + 1))}
      {#if x < width && x + w > 0}
        <span
          class="overlap"
          class:sel={i === ed.sel}
          class:edited={data.doc.transitions[i]?.edited}
          class:warn={data.doc.transitions[i]?.tempoMode === "native"}
          style:left="{x}px"
          style:width="{w}px"
          style:top="{RULER}px"
          style:height="{2 * ROW + GAP}px"
        ></span>
        {#if w > 46}
          <button
            class="tlabel"
            class:sel={i === ed.sel}
            style:left="{x + 2}px"
            style:max-width="{w - 4}px"
            onpointerdown={(ev) => ev.stopPropagation()}
            onclick={() => {
              ed.select(i);
              onfocus();
            }}
          >
            {t(`planner.editor.techniques.${data.doc.transitions[i]?.technique ?? "long-blend"}` as Key)}{data.doc.transitions[i]?.edited ? " ●" : ""}
          </button>
        {/if}
      {/if}
    {/each}

    {#each visible as s (s.track)}
      {@const left = toX(view, s.setStart) + offset(s.track)}
      {@const w = (s.setEnd - s.setStart) * view.pxPerSec}
      {@const track = data.doc.tracks[s.track]}
      {@const key = app.trackById.get(track?.id ?? -1)?.key ?? ""}
      <div
        class="block"
        class:a={s.track === ed.sel}
        class:b={s.track === ed.sel + 1}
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
          {#if key}<i class="kdot" style:background={keyColor(key)}></i><span class="meta">{key}</span>{/if}
          {#if track?.bpm}<span class="meta">{track.bpm.toFixed(1)}</span>{/if}
        </button>
      </div>
    {/each}

    <span class="rowtag a" style:top="{rowY(0) + CHIP + 2}px">A</span>
    <span class="rowtag b" style:top="{rowY(1) + CHIP + 2}px">B</span>

    <!-- automation: the selected transition's curves, aligned with the tracks -->
    <div class="split" style:top="{RULER + 2 * ROW + GAP + 4}px">
      <span>{t("planner.studio.automation")}</span>
      <div class="seg small lanes" onpointerdown={(e) => e.stopPropagation()} role="radiogroup" tabindex="-1" aria-label={t("planner.studio.automation")}>
        {#each LANES as l (l.id)}
          <button role="radio" aria-checked={ed.lane === l.id} class:on={ed.lane === l.id} onclick={() => (ed.lane = l.id)}><i class="dot l-{l.id}"></i>{t(`planner.editor.lanes.${l.id}`)}</button>
        {/each}
      </div>
      <span class="hint">{t("planner.editor.pointsHint")}</span>
    </div>
    {#if curveBox && ed.transition}
      {#each ["a", "b"] as const as deck, i (deck)}
        <div class="curves" style:left="{curveBox.left + offset(deck === "a" ? ed.sel : ed.sel + 1)}px" style:width="{curveBox.w}px" style:top="{laneY(i)}px" style:height="{laneH}px">
          <CurveLane
            t={ed.transition}
            {deck}
            lane={ed.lane}
            x0={win.x0}
            x1={win.x1}
            beat={ed.beat}
            height={laneH}
            onchange={(p, done) => curveChange(deck, p, done)}
          />
        </div>
      {/each}
    {:else}
      <div class="lanehint" style:top="{lanesTop}px" style:height="{2 * laneH + GAP}px">
        <button class="btn" onpointerdown={(e) => e.stopPropagation()} onclick={onfocus}>{t("planner.studio.zoomToEdit")}</button>
      </div>
    {/if}
    <span class="lanetag a" style:top="{laneY(0) + 4}px">A</span>
    <span class="lanetag b" style:top="{laneY(1) + 4}px">B</span>

    {@const head = toX(view, ed.position)}
    {#if head >= 0 && head <= width}
      <span class="head" style:left="{head}px"><i></i></span>
    {/if}
  {/if}
</div>

<style>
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
  .lanebg {
    position: absolute;
    left: 0;
    right: 0;
    background: rgb(255 255 255 / 0.018);
    pointer-events: none;
  }
  .lanebg {
    background: rgb(255 255 255 / 0.028);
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
  .phraseline {
    position: absolute;
    width: 1px;
    background: rgb(255 255 255 / 0.05);
    pointer-events: none;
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
  .kdot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    flex: none;
  }
  .block.a .chip b {
    color: var(--accent);
  }
  .block.b .chip b {
    color: var(--hc-f);
  }
  .rowtag,
  .lanetag {
    position: absolute;
    left: 6px;
    padding: 0 5px;
    border-radius: 4px;
    font: 700 10px var(--font-ui);
    background: rgb(0 0 0 / 0.55);
    pointer-events: none;
  }
  .rowtag.a,
  .lanetag.a {
    color: var(--accent);
  }
  .rowtag.b,
  .lanetag.b {
    color: var(--hc-f);
  }
  .split {
    position: absolute;
    left: 0;
    right: 0;
    height: 22px;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 0 10px;
    font-size: 11px;
    color: var(--text-3);
    border-top: 1px solid var(--border);
    padding-top: 4px;
    pointer-events: none;
  }
  .split .lanes {
    pointer-events: auto;
  }
  .split .lanes > button {
    height: 20px;
    padding: 0 8px;
    font-size: 11px;
  }
  .split .lanes .dot {
    margin-right: 5px;
  }
  .split > span:first-child {
    text-transform: uppercase;
    letter-spacing: 0.08em;
    font-weight: 600;
    font-size: 10px;
  }
  .split .hint {
    margin-left: auto;
    font-size: 10.5px;
  }
  .dot {
    display: inline-block;
    width: 7px;
    height: 7px;
    border-radius: 50%;
  }
  .l-volume { background: var(--text); }
  .l-low { background: var(--hc-b); }
  .l-mid { background: var(--hc-d); }
  .l-high { background: var(--hc-g); }
  .l-filter { background: var(--hc-h); }
  .l-echo { background: var(--hc-e); }
  .curves {
    position: absolute;
    display: flex;
    cursor: crosshair;
    border-radius: 8px;
    box-shadow: 0 0 0 1px rgb(255 255 255 / 0.06);
  }
  .lanehint {
    position: absolute;
    left: 0;
    right: 0;
    display: flex;
    align-items: center;
    justify-content: center;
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
