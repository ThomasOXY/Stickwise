<script lang="ts">
  import { Pause, Play, Redo2, Repeat, RotateCcw, Undo2 } from "@lucide/svelte";
  import { t } from "./i18n.svelte";
  import type { MixEditor } from "./mixEditor.svelte";
  import { LANES, LANE_FLOOR_DB, deckAt, lengthBeats, valueLabel } from "./mixMath";

  let { ed }: { ed: MixEditor } = $props();

  const TECHNIQUES = ["long-blend", "breakdown-blend", "drop-swap", "double-drop", "echo-out"] as const;
  const LENGTHS = [8, 16, 32, 64];

  const tr = $derived(ed.transition);
  const a = $derived(ed.data?.doc.tracks[ed.sel]);
  const b = $derived(ed.data?.doc.tracks[ed.sel + 1]);
  const setBpm = $derived(ed.data?.timeline.setBpm[ed.sel] ?? 0);
  const words = $derived({ kill: t("planner.editor.kill"), off: t("planner.editor.off") });
  const nowA = $derived(tr ? deckAt(tr.a, ed.beat) : null);
  const nowB = $derived(tr ? deckAt(tr.b, ed.beat) : null);
  const bar = (beat: number) => Math.floor(beat / 4) + 1;
  const pitch = $derived(b && b.bpm > 0 && setBpm > 0 ? (setBpm / b.bpm - 1) * 100 : 0);
  /** Where B's bass comes in: the first point of its low band above kill. */
  const swapBeat = $derived(tr?.b.low?.find((p) => p.value > LANE_FLOOR_DB)?.beat ?? null);
  const fmt = (n: number) => `${n > 0 ? "+" : ""}${n.toFixed(1)}`;
</script>

{#if tr && a && b}
  <aside class="inspector">
    <div class="group">
      <span class="eyebrow">{t("planner.editor.technique")}</span>
      <div class="seg wrap">
        {#each TECHNIQUES as id}
          <button class:on={tr.technique === id} onclick={() => ed.setTechnique(id)}>{t(`planner.editor.techniques.${id}`)}</button>
        {/each}
      </div>
    </div>
    <div class="group">
      <span class="eyebrow">{t("planner.editor.length")} · {t("planner.editor.realLength", { bars: Math.round(lengthBeats(tr) / 4) })}</span>
      <div class="seg" title={tr.technique === "long-blend" ? undefined : t("planner.editor.lengthFixed")}>
        {#each LENGTHS as n}
          <button class:on={tr.technique === "long-blend" && tr.bars === n} disabled={tr.technique !== "long-blend"} onclick={() => ed.setBars(n)}>{n}</button>
        {/each}
      </div>
    </div>
    <div class="group">
      <span class="eyebrow">{t("planner.editor.tempo")}</span>
      {#if tr.tempoMode === "native"}
        <p class="warn">{t("planner.editor.tempoNative", { diff: fmt(b.bpm - setBpm) })}</p>
      {:else}
        <p class="sub">{t("planner.editor.tempoHold", { from: b.bpm.toFixed(1), to: setBpm.toFixed(1), pct: fmt(pitch) })}</p>
      {/if}
    </div>
    <div class="group">
      <span class="eyebrow">{t("planner.editor.start")}</span>
      <p class="sub">{t("planner.editor.startText", { a: bar(tr.startAtBeat), b: bar(tr.cueInBeat) })}</p>
      <p class="hint">{t("planner.editor.dragStart")}</p>
    </div>
    <div class="group">
      <span class="eyebrow">{t("planner.editor.now", { beat: Math.round(ed.beat) })}</span>
      <table>
        <tbody>
          <tr class="head"><td></td><td class="a">A</td><td class="b">B</td></tr>
          {#each LANES as l (l.id)}
            <tr>
              <td class="sub"><i class="dot l-{l.id}"></i>{t(`planner.editor.lanes.${l.id}`)}</td>
              <td class="readout">{nowA ? valueLabel(l.id, nowA[l.id], words) : ""}</td>
              <td class="readout">{nowB ? valueLabel(l.id, nowB[l.id], words) : ""}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
    <div class="transport">
      <button class="btn primary" onclick={() => ed.playTransition()}>
        {#if ed.playing}<Pause size={14} /> {t("planner.editor.pause")}{:else}<Play size={13} fill="currentColor" /> {t("planner.editor.play")}{/if}
      </button>
      <button class="btn" class:on={ed.looping} onclick={() => ed.toggleLoop()} title="L"><Repeat size={14} /> {t("planner.editor.loop")}</button>
      <button class="btn ghost" onclick={() => ed.resetToTechnique()}><RotateCcw size={14} /> {t("planner.editor.reset")}</button>
      <button class="btn ghost icon" onclick={() => ed.undo()} disabled={!ed.canUndo} title="{t('planner.editor.undo')} (⌘Z)" aria-label={t("planner.editor.undo")}><Undo2 size={14} /></button>
      <button class="btn ghost icon" onclick={() => ed.redo()} disabled={!ed.canRedo} title="{t('planner.editor.redo')} (⇧⌘Z)" aria-label={t("planner.editor.redo")}><Redo2 size={14} /></button>
    </div>
    <div class="group">
      <span class="eyebrow">{t("planner.editor.stick")}</span>
      <p class="sub">
        {t("planner.editor.stickA", { title: b.title, bar: bar(tr.startAtBeat) })}{#if swapBeat != null}, {t("planner.editor.stickSwap", { bar: bar(tr.startAtBeat + swapBeat) })}{/if}<br />
        {t("planner.editor.stickB", {
          bar: bar(tr.cueInBeat),
          tempo: tr.tempoMode === "native" ? t("planner.editor.ownTempo") : t("planner.editor.pitch", { pct: fmt(pitch) }),
        })}
      </p>
    </div>
  </aside>
{/if}

<style>
  .inspector {
    flex: none;
    width: 300px;
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 14px;
    background: var(--surface-2);
    border-radius: 12px;
    overflow-y: auto;
  }
  .group {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .group p {
    margin: 0;
  }
  .seg.wrap {
    flex-wrap: wrap;
  }
  .seg > button {
    flex: 1;
    height: 28px;
    padding: 0 8px;
    font-size: 12px;
    white-space: nowrap;
  }
  .sub {
    font-size: 12px;
    color: var(--text-2);
  }
  .hint {
    font-size: 11px;
    color: var(--text-3);
  }
  .warn {
    font-size: 12px;
    color: var(--warning);
  }
  table {
    width: 100%;
    border-collapse: collapse;
    font-size: 12px;
  }
  td {
    padding: 1px 0;
  }
  .head td {
    font-size: 11px;
    font-weight: 600;
  }
  .a {
    color: var(--accent);
  }
  .b {
    color: var(--hc-f);
  }
  .dot {
    display: inline-block;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    margin-right: 6px;
  }
  .l-volume { background: var(--text); }
  .l-low { background: var(--hc-b); }
  .l-mid { background: var(--hc-d); }
  .l-high { background: var(--hc-g); }
  .l-filter { background: var(--hc-h); }
  .l-echo { background: var(--hc-e); }
  .transport {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .btn.on {
    background: var(--accent-soft);
    color: var(--accent);
  }
</style>
