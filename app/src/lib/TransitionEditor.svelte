<script lang="ts">
  import { TriangleAlert } from "@lucide/svelte";
  import CurveLane from "./CurveLane.svelte";
  import FocusDeck from "./FocusDeck.svelte";
  import { time } from "./format";
  import { t, type Key } from "./i18n.svelte";
  import type { MixEditor } from "./mixEditor.svelte";
  import { LANES, lengthBeats, toY, valueAt, valueLabel, type Lane, type MixPoint } from "./mixMath";

  let {
    ed,
    warnings = [],
    expanded = false,
    focusBottom = $bindable(null),
  }: {
    ed: MixEditor;
    warnings?: string[];
    expanded?: boolean;
    /** Where the transition itself sits on the editor's scale (px from the editor's left edge), for the wedge. */
    focusBottom?: [number, number] | null;
  } = $props();

  const GUTTER = 72;
  const LANE_H = 156;
  /** Extra beats shown outside the editable part (8 bars each side). */
  const MARGIN = 8;
  const RAMPS: [number, string][] = [
    [0, "planner.studio.cut"],
    [0.5, "½"],
    [1, "1"],
    [2, "2"],
    [4, "4"],
    [8, "8"],
  ];

  const data = $derived(ed.data);
  const tr = $derived(ed.transition);
  const a = $derived(data?.doc.tracks[ed.sel]);
  const b = $derived(data?.doc.tracks[ed.sel + 1]);
  const span = $derived(ed.span);
  const len = $derived(tr ? lengthBeats(tr) : 64);
  /** The window freezes while something is dragged, so the scale stays under the pointer. */
  let frozen = $state<{ active: [number, number] } | null>(null);
  const active = $derived<[number, number]>(frozen?.active ?? [ed.window.x0, ed.window.x1]);
  const x0 = $derived(active[0] - MARGIN);
  const x1 = $derived(active[1] + MARGIN);
  const freeze = () => (frozen ??= { active: [active[0], active[1]] });
  const setBpm = $derived(data?.timeline.setBpm[ed.sel] ?? 0);
  const words = $derived({ kill: t("planner.editor.kill"), off: t("planner.editor.off") });
  const lane = $derived(LANES.find((l) => l.id === ed.lane)!);
  const nowA = $derived(tr ? valueAt(tr.a[ed.lane], ed.beat, lane.def) : lane.def);
  const nowB = $derived(tr ? valueAt(tr.b[ed.lane], ed.beat, lane.def) : lane.def);
  const shortTitle = (s: string | undefined) => (s ?? "").replace(/\s*\(.*$/, "").split(" - ").pop() ?? "";
  const deckH = $derived(expanded ? 136 : 112);

  // ---- ruler: bars counted from the transition (bar 1 = its start) ----
  let rw = $state(800);
  const bx = (beat: number) => ((beat - x0) / (x1 - x0)) * rw;
  const bars = $derived.by(() => {
    const out: { x: number; n: number; label: boolean }[] = [];
    for (let k = Math.ceil(x0 / 4) * 4; k <= x1; k += 4) {
      const n = k / 4 + (k >= 0 ? 1 : 0);
      out.push({ x: bx(k), n, label: ((k / 4) % 4 + 4) % 4 === 0 });
    }
    return out;
  });

  // ---- editing ----
  let startDrag = false;
  function startChange(beat: number, done: boolean) {
    if (!done) freeze();
    const applied = ed.edit((x) => {
      x.startAtBeat = beat;
    }, { save: done, record: !startDrag });
    startDrag = done ? false : startDrag || applied;
    if (done) frozen = null;
  }
  let curveDrag = false;
  function curveChange(deck: "a" | "b", points: MixPoint[], done: boolean, laneId: Lane = ed.lane) {
    if (!done) freeze();
    const applied = ed.edit((x) => {
      (deck === "a" ? x.a : x.b)[laneId] = points;
    }, { save: done, record: !curveDrag });
    curveDrag = done ? false : curveDrag || applied;
    if (done) frozen = null;
  }

  $effect(() => {
    focusBottom = tr ? [GUTTER + bx(0), GUTTER + bx(len)] : null;
  });

  /** Tiny curve of one knob for the "all knobs" rows. */
  function mini(points: MixPoint[] | undefined, id: Lane, def: number, w: number, h: number): string {
    let d = "";
    for (let i = 0; i <= 80; i++) {
      const beat = x0 + (i / 80) * (x1 - x0);
      d += `${i ? "L" : "M"}${((i / 80) * w).toFixed(1)},${(2 + (1 - toY(id, valueAt(points, beat, def))) * (h - 4)).toFixed(1)}`;
    }
    return d;
  }
  let mw = $state(800);
</script>

{#if tr && a && b && span}
  <section class="editor">
    <header class="head">
      <span class="lbl">{t("planner.studio.transitionLabel")}</span>
      <span class="num"><b class="ca">{ed.sel + 1}</b> → <b class="cb">{ed.sel + 2}</b></span>
      <span class="title">{t("planner.studio.into", { a: shortTitle(a.title), b: shortTitle(b.title) })}</span>
      <span class="meta">{t(`planner.editor.techniques.${tr.technique}` as Key)} · <b class="readout">{Math.round(len / 4)}</b> {t("planner.studio.barsShort")} · <span class="readout">{time(span[0])} – {time(span[1])}</span></span>
      {#if tr.edited}<span class="badge">{t("planner.editor.edited")}</span>{/if}
      {#if warnings.length}
        <span class="warn" title={warnings.join("\n")}><TriangleAlert size={13} /> {warnings[0]}</span>
      {/if}
    </header>

    <div class="ruler" style:height="{expanded ? 44 : 28}px">
      <div class="g" style:width="{GUTTER}px"></div>
      <div class="scale" bind:clientWidth={rw}>
        {#if expanded}
          {#each bars as g (g.n)}
            {#if g.label}<span class="time readout" style:left="{g.x}px">{time(span[0] + ((g.n > 0 ? g.n - 1 : g.n) * 4) * ed.beatSecs)}</span>{/if}
          {/each}
        {/if}
        {#each bars as g (g.n)}
          <span class="bar" class:lab={g.label} style:left="{g.x}px">{#if g.label}<i class="readout">{g.n}</i>{/if}</span>
        {/each}
        <span class="range" style:left="{bx(0)}px" style:width="{bx(len) - bx(0)}px"></span>
        {#if expanded}
          <span class="pill" style:left="{(bx(0) + bx(len)) / 2}px">{t(`planner.editor.techniques.${tr.technique}` as Key)} {Math.round(len / 4)}</span>
        {/if}
      </div>
    </div>

    <FocusDeck
      deck="a"
      track={a}
      index={ed.sel}
      anchor={tr.startAtBeat}
      {x0}
      {x1}
      {active}
      wave={ed.wave(a.id)}
      volume={tr.a.volume}
      beat={ed.beat}
      height={deckH}
      ondrag={startChange}
    />
    <FocusDeck
      deck="b"
      track={b}
      index={ed.sel + 1}
      anchor={tr.cueInBeat}
      {x0}
      {x1}
      {active}
      wave={ed.wave(b.id)}
      volume={tr.b.volume}
      beat={ed.beat}
      height={deckH}
      tempoText={tr.tempoMode === "native" ? `${b.bpm.toFixed(1)}` : `${b.bpm.toFixed(1)} → ${setBpm.toFixed(1)}`}
    />

    <div class="autohead">
      <b>{t("planner.studio.automation")}</b>
      <div class="seg small" role="radiogroup" aria-label={t("planner.studio.automation")}>
        {#each LANES as l (l.id)}
          <button role="radio" aria-checked={ed.lane === l.id} class:on={ed.lane === l.id} onclick={() => (ed.lane = l.id)}><i class="dot l-{l.id}"></i>{t(`planner.editor.lanes.${l.id}`)}</button>
        {/each}
      </div>
      <div class="ramp" title={t("planner.studio.rampHint")}>
        <span>{t("planner.studio.ramp")}</span>
        <div class="seg small">
          {#each RAMPS as [bars, label] (bars)}
            <button onclick={() => ed.setRamp(bars)}>{label.startsWith("planner.") ? t(label as Key) : label}</button>
          {/each}
        </div>
        <div class="seg small" role="radiogroup" aria-label={t("planner.studio.rampShape")}>
          <button role="radio" aria-checked={ed.rampShape === "linear"} class:on={ed.rampShape === "linear"} onclick={() => (ed.rampShape = "linear")} title={t("planner.studio.linear")}>⟋</button>
          <button role="radio" aria-checked={ed.rampShape === "smooth"} class:on={ed.rampShape === "smooth"} onclick={() => (ed.rampShape = "smooth")} title={t("planner.studio.smooth")}>∫</button>
        </div>
      </div>
      <span class="hint">{t("planner.editor.pointsHint")}</span>
      <span class="now">
        {t("planner.studio.atHead")} <i class="dot l-{ed.lane}"></i>{t(`planner.editor.lanes.${ed.lane}`)}
        <span class="ca">A</span> <b class="readout">{valueLabel(ed.lane, nowA, words)}</b>
        <span class="cb">B</span> <b class="readout">{valueLabel(ed.lane, nowB, words)}</b>
      </span>
    </div>

    {#each ["a", "b"] as const as deck (deck)}
      <div class="lane {deck}" style:height="{LANE_H}px">
        <div class="gutter" style:width="{GUTTER - 10}px">
          <b>{deck.toUpperCase()}</b><span>{t(`planner.editor.lanes.${ed.lane}`)}</span>
        </div>
        <div class="curve">
          <CurveLane t={tr} {deck} lane={ed.lane} {x0} {x1} beat={ed.beat} height={LANE_H} onchange={(p, done) => curveChange(deck, p, done)} />
          <span class="off" style:left="0" style:width="{((active[0] - x0) / (x1 - x0)) * 100}%"></span>
          <span class="off" style:right="0" style:width="{((x1 - active[1]) / (x1 - x0)) * 100}%"></span>
        </div>
      </div>
    {/each}

    {#if expanded}
      <div class="knobs" bind:clientWidth={mw}>
        {#each LANES.filter((l) => l.id !== ed.lane) as l (l.id)}
          <button class="krow" onclick={() => (ed.lane = l.id)}>
            <span class="kname" style:width="{GUTTER}px"><i class="dot l-{l.id}"></i>{t(`planner.editor.lanes.${l.id}`)}</span>
            <svg width={Math.max(10, mw - GUTTER)} height="24">
              <path d={mini(tr.a[l.id], l.id, l.def, Math.max(10, mw - GUTTER), 24)} class="ka" />
              <path d={mini(tr.b[l.id], l.id, l.def, Math.max(10, mw - GUTTER), 24)} class="kb" />
            </svg>
          </button>
        {/each}
      </div>
    {/if}
  </section>
{/if}

<style>
  .editor {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    background: var(--surface-1);
    border-radius: 12px 12px 0 0;
    overflow-y: auto;
    overflow-x: hidden;
    position: relative;
  }
  .head {
    flex: none;
    height: 52px;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 0 20px;
  }
  .lbl {
    font-size: 12px;
    color: var(--text-3);
  }
  .num {
    font: 700 20px var(--font-readout);
    color: var(--text-3);
  }
  .ca {
    color: var(--accent);
  }
  .cb {
    color: var(--hc-f);
  }
  .title {
    font-size: 15px;
    font-weight: 600;
  }
  .meta {
    font-size: 12px;
    color: var(--text-2);
  }
  .meta b {
    color: var(--text);
  }
  .badge {
    padding: 1px 7px;
    border-radius: 5px;
    font-size: 11px;
    font-weight: 600;
    background: var(--accent-soft);
    color: var(--accent);
  }
  .warn {
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 4px 10px;
    border-radius: 6px;
    font-size: 12px;
    color: var(--warning);
    background: var(--warning-soft);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--warning) 30%, transparent);
    max-width: 40%;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .ruler {
    flex: none;
    display: flex;
    border-bottom: 1px solid var(--border);
  }
  .scale {
    position: relative;
    flex: 1;
    overflow: hidden;
  }
  .bar {
    position: absolute;
    bottom: 0;
    width: 1px;
    height: 6px;
    background: rgb(255 255 255 / 0.15);
  }
  .bar.lab {
    height: 14px;
    background: rgb(255 255 255 / 0.3);
  }
  .bar i {
    position: absolute;
    left: 4px;
    bottom: 1px;
    font-size: 11px;
    font-style: normal;
    color: var(--text-2);
  }
  .time {
    position: absolute;
    top: 4px;
    font-size: 10.5px;
    color: var(--text-3);
    padding-left: 4px;
  }
  .range {
    position: absolute;
    bottom: 0;
    height: 3px;
    background: var(--accent);
  }
  .pill {
    position: absolute;
    top: 4px;
    transform: translateX(-50%);
    padding: 1px 10px;
    border-radius: 4px;
    background: var(--accent);
    color: var(--on-accent);
    font-size: 11px;
    font-weight: 600;
    white-space: nowrap;
  }
  .autohead {
    flex: none;
    height: 44px;
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 0 20px;
    border-bottom: 1px solid var(--hairline);
  }
  .autohead > b {
    font-size: 13px;
  }
  .seg.small > button {
    height: 26px;
    padding: 0 9px;
    font-size: 12px;
  }
  .ramp {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--text-3);
  }
  .hint {
    font-size: 11.5px;
    color: var(--text-3);
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    min-width: 0;
    flex: 1;
  }
  .now {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--text-3);
    white-space: nowrap;
  }
  .now b {
    color: var(--text);
    font-size: 13px;
    min-width: 46px;
  }
  .lane {
    flex: none;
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
    margin-left: 10px;
    border-left: 3px solid var(--accent);
    box-sizing: border-box;
  }
  .lane.b .gutter {
    border-left-color: var(--hc-f);
  }
  .gutter b {
    font: 700 16px var(--font-readout);
    color: var(--accent);
  }
  .lane.b .gutter b {
    color: var(--hc-f);
  }
  .gutter span {
    font-size: 11px;
    color: var(--text-3);
  }
  .curve {
    position: relative;
    flex: 1;
    min-width: 0;
    display: flex;
  }
  .curve :global(.lane) {
    border-radius: 0;
    background: rgb(255 255 255 / 0.02);
  }
  .off {
    position: absolute;
    top: 0;
    bottom: 0;
    background: rgb(5 6 8 / 0.55);
    pointer-events: none;
  }
  .knobs {
    flex: none;
    display: flex;
    flex-direction: column;
    padding: 6px 0;
  }
  .krow {
    display: flex;
    align-items: center;
    border: 0;
    background: none;
    padding: 0;
    height: 26px;
    text-align: left;
  }
  .krow:hover {
    background: rgb(255 255 255 / 0.03);
  }
  .kname {
    flex: none;
    display: flex;
    align-items: center;
    gap: 6px;
    padding-left: 12px;
    font-size: 11px;
    color: var(--text-3);
  }
  .krow path {
    fill: none;
    stroke-width: 1.3;
    opacity: 0.85;
  }
  .ka {
    stroke: var(--accent);
  }
  .kb {
    stroke: var(--hc-f);
  }
  .dot {
    display: inline-block;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    margin-right: 5px;
  }
  .l-volume { background: var(--text); }
  .l-low { background: var(--hc-b); }
  .l-mid { background: var(--hc-d); }
  .l-high { background: var(--hc-g); }
  .l-filter { background: var(--hc-h); }
  .l-echo { background: var(--hc-e); }
</style>
