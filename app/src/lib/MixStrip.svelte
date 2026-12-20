<script lang="ts">
  import type { MixTimeline } from "./api";
  import { time } from "./format";
  import { t } from "./i18n.svelte";

  let {
    timeline,
    titles,
    position,
    onseek,
  }: {
    timeline: MixTimeline;
    /** Title of each track of the mix, by index. */
    titles: string[];
    /** Set seconds being heard. */
    position: number;
    onseek: (secs: number) => void;
  } = $props();

  const total = $derived(Math.max(1, timeline.total));
  const pct = (secs: number) => `${(Math.max(0, Math.min(total, secs)) / total) * 100}%`;

  let strip: HTMLDivElement | undefined = $state();

  function seek(e: MouseEvent) {
    if (!strip) return;
    const r = strip.getBoundingClientRect();
    onseek(((e.clientX - r.left) / r.width) * total);
  }

  function key(e: KeyboardEvent) {
    const step = e.shiftKey ? 30 : 5;
    if (e.key === "ArrowRight") onseek(Math.min(total, position + step));
    else if (e.key === "ArrowLeft") onseek(Math.max(0, position - step));
  }
</script>

<div class="mixstrip">
  <div
    class="lanes"
    bind:this={strip}
    role="slider"
    tabindex="0"
    aria-label={t("planner.mix.title")}
    aria-valuemin={0}
    aria-valuemax={Math.round(total)}
    aria-valuenow={Math.round(position)}
    title={t("planner.mix.seekHint")}
    onclick={seek}
    onkeydown={key}
  >
    {#each timeline.transitions as [s, e], i (i)}
      <span class="blend" style:left={pct(s)} style:width={pct(e - s)}></span>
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
    <span class="head" style:left={pct(position)}></span>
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
  .lanes {
    position: relative;
    height: 52px;
    border-radius: 8px;
    background: var(--surface-2);
    cursor: pointer;
    overflow: hidden;
    outline: none;
  }
  .lanes:focus-visible {
    box-shadow: 0 0 0 2px var(--accent);
  }
  .blend {
    position: absolute;
    top: 0;
    bottom: 0;
    background: color-mix(in srgb, var(--accent) 14%, transparent);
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
