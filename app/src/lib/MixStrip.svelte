<script lang="ts">
  import type { MixTimeline } from "./api";
  import { time } from "./format";
  import { t } from "./i18n.svelte";

  let {
    timeline,
    titles,
    position,
    onseek,
    sel = null,
    edited = [],
    warn = [],
    zoom = 1,
    viewport = null,
    onselect,
  }: {
    timeline: MixTimeline;
    /** Title of each track of the mix, by index. */
    titles: string[];
    /** Set seconds being heard. */
    position: number;
    onseek: (secs: number) => void;
    /** Selected transition (the editor), or none. */
    sel?: number | null;
    /** Per transition: edited by the DJ. */
    edited?: boolean[];
    /** Per transition: B plays at its own tempo (over 8 BPM). */
    warn?: boolean[];
    /** 1 = whole set in view. */
    zoom?: number;
    /** The stretch (set seconds) the studio shows, drawn as a box. */
    viewport?: [number, number] | null;
    /** Click picks the transition at or before that time (the editor). */
    onselect?: (k: number, secs: number) => void;
  } = $props();

  const total = $derived(Math.max(1, timeline.total));
  const pct = (secs: number) => `${(Math.max(0, Math.min(total, secs)) / total) * 100}%`;

  let scroller: HTMLDivElement | undefined = $state();
  let inner: HTMLDivElement | undefined = $state();

  function at(e: MouseEvent): number {
    if (!inner) return 0;
    const r = inner.getBoundingClientRect();
    return ((e.clientX - r.left) / r.width) * total;
  }

  function click(e: MouseEvent) {
    const secs = at(e);
    if (onselect && timeline.transitions.length) {
      // The transition this moment belongs to: the last one starting before it (or the first).
      let k = 0;
      timeline.transitions.forEach(([s], i) => {
        if (s <= secs) k = i;
      });
      onselect(k, secs);
    } else onseek(secs);
  }

  function key(e: KeyboardEvent) {
    const step = e.shiftKey ? 30 : 5;
    if (e.key === "ArrowRight") onseek(Math.min(total, position + step));
    else if (e.key === "ArrowLeft") onseek(Math.max(0, position - step));
  }

  // Zoomed in: keep the play head in view.
  $effect(() => {
    if (!scroller || zoom <= 1) return;
    const w = scroller.scrollWidth;
    const x = (position / total) * w;
    const view = scroller.clientWidth;
    if (x < scroller.scrollLeft + 40 || x > scroller.scrollLeft + view - 40) scroller.scrollLeft = Math.max(0, x - view / 3);
  });
</script>

<div class="mixstrip">
  <div class="scroller" bind:this={scroller}>
    <div
      class="lanes"
      bind:this={inner}
      style:width="{zoom * 100}%"
      role="slider"
      tabindex="0"
      aria-label={t("planner.mix.title")}
      aria-valuemin={0}
      aria-valuemax={Math.round(total)}
      aria-valuenow={Math.round(position)}
      title={t("planner.mix.seekHint")}
      onclick={click}
      onkeydown={key}
    >
      {#each timeline.transitions as [s, e], i (i)}
        <span class="blend" class:sel={sel === i} class:edited={edited[i]} class:warn={warn[i]} style:left={pct(s)} style:width={pct(e - s)}></span>
      {/each}
      {#each timeline.segments as seg (seg.track)}
        <span
          class="seg"
          class:b={seg.track % 2 === 1}
          style:left={pct(seg.setStart)}
          style:width={pct(seg.setEnd - seg.setStart)}
          title="{seg.track + 1}. {titles[seg.track] ?? ''} · {time(seg.setStart)}"
        >
          <span class="label">{seg.track + 1}. {titles[seg.track] ?? ""}</span>
        </span>
      {/each}
      {#if viewport}
        <span class="viewport" style:left={pct(viewport[0])} style:width={pct(viewport[1] - viewport[0])}></span>
      {/if}
      <span class="head" style:left={pct(position)}></span>
    </div>
  </div>
  <div class="times readout">
    <span>{time(position)}</span>
    <span>{time(timeline.total)}</span>
  </div>
</div>

<style>
  .mixstrip {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .scroller {
    overflow-x: auto;
    border-radius: 8px;
    background: var(--surface-2);
  }
  .lanes {
    position: relative;
    height: 52px;
    min-width: 100%;
    cursor: pointer;
    outline: none;
  }
  .lanes:focus-visible {
    box-shadow: inset 0 0 0 2px var(--accent);
  }
  .blend {
    position: absolute;
    top: 0;
    bottom: 0;
    background: color-mix(in srgb, var(--accent) 14%, transparent);
  }
  .blend.warn {
    background: color-mix(in srgb, var(--warning) 20%, transparent);
  }
  .blend.sel {
    background: color-mix(in srgb, var(--accent) 32%, transparent);
    box-shadow: inset 0 0 0 1px var(--accent);
  }
  .blend.edited::after {
    content: "";
    position: absolute;
    top: 3px;
    right: 3px;
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: var(--accent);
  }
  .seg {
    position: absolute;
    top: 4px;
    height: 20px;
    border-radius: 5px;
    background: color-mix(in srgb, var(--text-2) 22%, transparent);
    overflow: hidden;
    display: flex;
    align-items: center;
    pointer-events: none;
  }
  .seg.b {
    top: 28px;
  }
  .label {
    padding: 0 6px;
    font-size: 11px;
    color: var(--text-2);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .viewport {
    position: absolute;
    top: 0;
    bottom: 0;
    border: 1px solid color-mix(in srgb, var(--text) 55%, transparent);
    border-radius: 4px;
    background: rgb(255 255 255 / 0.04);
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
  .times {
    display: flex;
    justify-content: space-between;
    font-size: 11px;
    color: var(--text-3);
  }
</style>
