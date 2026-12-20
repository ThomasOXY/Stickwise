<script lang="ts">
  import { t as tr } from "./i18n.svelte";
  import { LANES, toY, valueAt, type Lane, type MixPoint, type MixTransitionDoc } from "./mixMath";

  let {
    t,
    x0,
    x1,
    lane,
    onpick,
  }: {
    t: MixTransitionDoc;
    x0: number;
    x1: number;
    /** The lane being edited. */
    lane: Lane;
    onpick: (lane: Lane) => void;
  } = $props();

  const W = 160;
  const H = 30;

  function path(pts: MixPoint[] | undefined, id: Lane, def: number): string {
    let d = "";
    for (let i = 0; i <= 50; i++) {
      const b = x0 + (i / 50) * (x1 - x0);
      const y = 2 + (1 - toY(id, valueAt(pts, b, def))) * (H - 4);
      d += `${i ? "L" : "M"}${((i / 50) * W).toFixed(1)},${y.toFixed(1)}`;
    }
    return d;
  }
</script>

<div class="minis">
  {#each LANES as l (l.id)}
    <button class="cell" class:on={l.id === lane} onclick={() => onpick(l.id)}>
      <span class="name">{tr(`planner.editor.lanes.${l.id}`)}</span>
      <svg viewBox="0 0 {W} {H}" preserveAspectRatio="none">
        <path d={path(t.a[l.id], l.id, l.def)} class="a" />
        <path d={path(t.b[l.id], l.id, l.def)} class="b" />
      </svg>
    </button>
  {/each}
</div>

<style>
  .minis {
    display: grid;
    grid-template-columns: repeat(6, 1fr);
    gap: 6px;
  }
  .cell {
    border: 0;
    border-radius: 6px;
    background: var(--surface-2);
    padding: 4px 6px;
    text-align: left;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .cell.on {
    box-shadow: inset 0 0 0 1px var(--accent);
  }
  .name {
    font-size: 10.5px;
    color: var(--text-3);
  }
  svg {
    width: 100%;
    height: 30px;
  }
  path {
    fill: none;
    stroke-width: 1.4;
    vector-effect: non-scaling-stroke;
    opacity: 0.8;
  }
  .a {
    stroke: var(--accent);
  }
  .b {
    stroke: var(--hc-f);
  }
</style>
