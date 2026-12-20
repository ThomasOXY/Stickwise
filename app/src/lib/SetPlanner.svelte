<script lang="ts">
  import { Check, LoaderCircle, Pause, Play, Route, Sparkles, Square, TrendingUp, TriangleAlert, Undo2, X } from "@lucide/svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { onDestroy, untrack } from "svelte";
  import { mix, structureApi } from "./api";
  import { structure } from "./structure.svelte";
  import { MixEditor } from "./mixEditor.svelte";
  import MixStudio from "./MixStudio.svelte";
  import { enterStudio, exitStudio } from "./studio";
  import MixStrip from "./MixStrip.svelte";
  import { cueTime, keyColor, time } from "./format";
  import { t, type Key } from "./i18n.svelte";
  import { PLAN_CURVES, PLAN_LEVELS, prefs } from "./prefs.svelte";
  import { app } from "./state.svelte";

  interface PlannedTrack {
    trackId: number;
    start: number;
    energy: number;
    target: number;
    bpm: number;
    key: string;
    mixInMs: number;
    mixOutMs: number;
    /** Bar 1 probably this many beats too early (suggestion). */
    downbeatShift: number | null;
  }
  interface Transition {
    from: number;
    to: number;
    keyRelation: string;
    keyOk: boolean;
    pitchPercent: number;
    tempoOk: boolean;
    bars: number;
    startAtMs: number;
    cueInMs: number;
    energyStep: number;
    technique: string;
    techniqueName: string;
    aMarks: [number, string][];
    bMarks: [number, string][];
    tips: string[];
    cost: number;
  }
  interface Plan {
    tracks: PlannedTrack[];
    leftOut: number[];
    transitions: Transition[];
    totalSeconds: number;
  }

  const LEVELS = PLAN_LEVELS;
  const CURVES = PLAN_CURVES;

  // From the settings; changed here, they hold for this plan.
  const d = prefs.value.planner;
  let minutes = $state(d.minutes);
  let level = $state(d.level);
  let curve = $state(d.curve);
  /** Keep the DJ's order (only plan transitions) or let the planner order the set. */
  let keepOrder = $state(d.keepOrder);
  /**
   * Where the transition cues go: `only` = the track keeps just A = Mix in and
   * B = Mix out (other hot cues backed up), `hot` = added on pads G/H,
   * `memory` = memory cues.
   */
  let cueMode = $state(d.cueMode);
  let backups = $state(0);
  let plan = $state<Plan | null>(null);
  let busy = $state(false);
  let applied = $state(false);
  let open = $state<number | null>(0);

  const set = $derived(app.currentPlaylist);
  const pool = $derived(new Set(set?.trackIds ?? []).size);
  const poolMinutes = $derived(Math.round((set?.trackIds ?? []).reduce((s, id) => s + (app.trackById.get(id)?.duration ?? 0), 0) / 60));
  const title = (id: number) => app.trackById.get(id)?.title ?? "?";
  const artist = (id: number) => app.trackById.get(id)?.artist ?? "";

  async function loadBackups() {
    if (set) backups = await invoke<number>("set_cue_backups", { setId: set.id }).catch(() => 0);
  }
  $effect(() => {
    void set?.id;
    loadBackups();
  });

  async function restore() {
    if (!set) return;
    await app.restoreSetCues(set.id);
    await loadBackups();
  }

  async function run() {
    if (!set) return;
    busy = true;
    applied = false;
    try {
      plan = await invoke<Plan>("plan_set", { setId: set.id, minutes, level, curve, keepOrder });
      open = 0;
    } catch (e) {
      app.error = String(e);
    } finally {
      busy = false;
    }
  }

  /** Tracks of the set still being analysed while "Apply" waits. */
  let waiting = $state<number[] | null>(null);
  let skipWait = false;

  /** Wait for the set's structure analysis (the DJ may skip); true if the plan must be recomputed. */
  async function waitForAnalysis(ids: number[]): Promise<{ redo: boolean; left: number[] }> {
    let left = await structureApi.pending(ids).catch(() => [] as number[]);
    const had = left.length > 0;
    skipWait = false;
    while (left.length && !skipWait) {
      waiting = left;
      await new Promise((r) => setTimeout(r, 1000));
      left = await structureApi.pending(ids).catch(() => [] as number[]);
    }
    waiting = null;
    return { redo: had && left.length === 0, left: skipWait ? left : [] };
  }

  async function apply() {
    if (!set || !plan) return;
    busy = true;
    try {
      const { redo, left } = await waitForAnalysis(plan.tracks.map((p) => p.trackId));
      if (redo) {
        // The analysis finished meanwhile: plan with it before writing cues.
        plan = await invoke<Plan>("plan_set", { setId: set.id, minutes, level, curve, keepOrder });
      }
      if (!plan) return;
      await invoke("apply_set_plan", {
        setId: set.id,
        order: plan.tracks.map((t) => t.trackId),
        leftOut: plan.leftOut,
        // Per track: mix in (from the transition into it), mix out (into the next one).
        // Per track: the cues of the transition into it and out of it.
        marks: plan.tracks.map((p, k) => [
          p.trackId,
          [
            ...(k > 0 ? plan!.transitions[k - 1].bMarks : [[p.mixInMs, "Mix in"]]),
            ...(k < plan!.transitions.length ? plan!.transitions[k].aMarks : [[p.mixOutMs, "Set end"]]),
          ],
        ]),
        mode: cueMode,
      });
      // The mix follows the new order; transitions the DJ did not edit follow the new plan.
      await mix.load(set.id, { level, curve, regenerate: true }).catch(() => null);
      if (left.length) structure.appliedEarly(set.id, left);
      else structure.reapplied(set.id);
      await app.reloadLibrary();
      app.cues = {};
      app.memCount = {};
      applied = true;
      const n = plan.transitions.length;
      app.view = "tracks";
      // Show the new cues right away on the deck.
      const first = plan.tracks[0]?.trackId;
      if (first != null) await app.selectTrack(first, true);
      else if (app.selectedTrack != null) await app.selectTrack(app.selectedTrack, true);
      app.notice =
        [
          t(keepOrder ? "planner.notice.kept" : "planner.notice.reordered", { name: set.name }),
          t(cueMode === "only" ? "planner.notice.only" : cueMode === "hot" ? "planner.notice.hot" : "planner.notice.memory", {
            count: n + 1,
          }),
          t("planner.notice.sync"),
        ].join(" ");
    } catch (e) {
      app.error = String(e);
    } finally {
      busy = false;
    }
  }


  // ---- structure analysis of the set's tracks ----
  // Opening a set analyses its tracks from the audio (and with CUE-DETR when installed).
  // Keyed on the id: a library reload makes a new playlist object, not a new set.
  const setId = $derived(set?.id);
  $effect(() => {
    if (setId == null) return;
    untrack(() => structureApi.analyze(set?.trackIds ?? [], true).catch(() => {}));
  });
  // New analyses of tracks in this set: plan again (and the mix, unless it plays).
  let reload: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    void structure.version;
    untrack(() => {
      const ids = new Set(set?.trackIds ?? []);
      if (!structure.last.some((id) => ids.has(id))) return;
      clearTimeout(reload);
      reload = setTimeout(async () => {
        if (!set || busy || waiting) return;
        if (plan) await run();
        if (ed.data && !ed.playing) await ed.load(set.id, { level, curve, regenerate: true });
      }, 2000);
    });
  });
  onDestroy(() => clearTimeout(reload));

  // ---- listening and editing: the set's mix, shared with the Mix view ----
  const ed = new MixEditor();
  /** The plan, or the mix editor (remembered). */
  const view = $derived(prefs.value.planner.view ?? "plan");
  function setView(v: "plan" | "mix") {
    prefs.set("planner", { view: v });
  }
  // The Mix view is the studio: full screen, without the app's menus.
  $effect(() => {
    if (view === "mix" && mixData) enterStudio();
    else exitStudio();
  });
  onDestroy(() => exitStudio());
  onDestroy(() => ed.dispose());
  const mixData = $derived(ed.data);
  /** Plan transition being previewed. */
  let playingIdx = $state<number | null>(null);
  $effect(() => {
    if (!ed.playing) playingIdx = null;
  });
  $effect(() => {
    const id = set?.id;
    void set?.trackIds.length;
    untrack(() => {
      if (!set || pool < 2) ed.reset(id ?? null);
      else ed.load(set.id, { level, curve });
    });
  });

  function togglePlay() {
    playingIdx = null;
    ed.toggle();
  }

  function seekTo(secs: number) {
    playingIdx = null;
    ed.seek(secs);
  }

  /** Why a plan transition can't be previewed: a track is missing, or the suggested order is not applied. */
  function previewBlock(tr: Transition): string {
    const ids = new Set(mixData?.doc.tracks.map((x) => x.id) ?? []);
    return ids.has(tr.from) && ids.has(tr.to) ? t("planner.mix.applyFirst") : t("planner.mix.trackMissing");
  }

  /** Index of a plan transition in the mix (they differ while a suggested order is not applied). */
  function mixIndex(tr: Transition): number {
    const tracks = mixData?.doc.tracks ?? [];
    return tracks.findIndex((x, k) => x.id === tr.from && tracks[k + 1]?.id === tr.to);
  }

  /** Play a transition from 8 bars before to 8 bars after. */
  function preview(i: number) {
    if (playingIdx === i) {
      ed.pause();
      playingIdx = null;
      return;
    }
    const tr = plan?.transitions[i];
    const k = tr ? mixIndex(tr) : -1;
    if (k < 0) return;
    playingIdx = i;
    ed.preview(k);
  }

  const warnings = $derived.by(() => {
    if (!mixData) return [] as string[];
    const w: string[] = [];
    if (mixData.missing.length) w.push(t("planner.mix.missing", { count: mixData.missing.length }));
    const name = (k: number) => mixData!.doc.tracks[k]?.title || "?";
    for (const i of mixData.issues) {
      if (i.kind === "stretchHigh") w.push(t("planner.mix.stretchHigh", { from: name(i.transition), to: name(i.transition + 1), percent: Math.abs(i.percent).toFixed(1) }));
      else if (i.kind === "noGrid") w.push(t("planner.mix.noGrid", { title: name(i.track) }));
      else if (i.kind === "pastEnd") w.push(t("planner.mix.pastEnd", { from: name(i.transition), to: name(i.transition + 1) }));
      else w.push(t("planner.mix.overlap", { from: name(i.transition), to: name(i.transition + 1) }));
    }
    return w;
  });

  const TECH_COLOR: Record<string, string> = {
    "long-blend": "var(--text-2)",
    "breakdown-blend": "var(--hc-f)",
    "drop-swap": "var(--hc-b)",
    "double-drop": "var(--hc-g)",
    "echo-out": "var(--hc-h)",
  };

  /** ok = harmonic and in tempo, boost = a deliberate energy key jump, warn = key or tempo off. */
  function kind(t: Transition): "ok" | "boost" | "warn" {
    if (!t.keyOk || !t.tempoOk) return "warn";
    return t.keyRelation === "+2" || t.keyRelation === "+7" ? "boost" : "ok";
  }
  const RELATION: Record<string, Key> = {
    same: "planner.relation.same",
    relative: "planner.relation.relative",
    "+1": "planner.relation.plus1",
    "-1": "planner.relation.minus1",
    "+2": "planner.relation.plus2",
    "+7": "planner.relation.plus7",
    diagonal: "planner.relation.diagonal",
    clash: "planner.relation.clash",
    "?": "planner.relation.unknown",
  };
  function relation(r: string): string {
    return r in RELATION ? t(RELATION[r]) : r;
  }
  function warnText(tr: Transition) {
    if (!tr.keyOk) return t(RELATION[tr.keyRelation] ?? "planner.relation.clash");
    return t("planner.tempoFar");
  }
  function bpmStep(i: number) {
    if (!plan) return "";
    const d = Math.round((plan.tracks[i + 1].bpm - plan.tracks[i].bpm) * 10) / 10;
    return `${d > 0 ? "+" : d < 0 ? "−" : ""}${Math.abs(d)} BPM`;
  }

  const counts = $derived.by(() => {
    const c = { ok: 0, boost: 0, warn: 0 };
    for (const t of plan?.transitions ?? []) c[kind(t)]++;
    return c;
  });
  /** 0–100: clean transitions count fully, boosts nearly, warnings not at all. */
  const score = $derived.by(() => {
    const n = plan?.transitions.length ?? 0;
    return n ? Math.round((100 * (counts.ok + 0.85 * counts.boost)) / n) : 100;
  });
  const maxPitch = $derived(Math.max(0, ...(plan?.transitions ?? []).map((t) => Math.abs(t.pitchPercent))));
  const lenMax = $derived(Math.max(60, Math.ceil(poolMinutes / 5) * 5, minutes));
</script>

<svelte:window
  onkeydown={(e) => {
    // Space plays the set in the Plan view (the Mix view has its own keys).
    const el = e.target as HTMLElement;
    if (view !== "plan" || e.code !== "Space" || e.repeat || el?.tagName === "INPUT" || el?.tagName === "TEXTAREA" || app.toolsOpen || !mixData) return;
    e.preventDefault();
    togglePlay();
  }}
/>

<section class="planner" class:mixview={view === "mix" && mixData}>
  {#if view === "mix" && mixData}
    <MixStudio
      {ed}
      {warnings}
      onplan={() => setView("plan")}
      onclose={() => {
        setView("plan");
        app.view = "tracks";
      }}
    />
  {:else}
  <aside class="settings">
    <div class="shead">
      <h2><Route size={17} /> {t("planner.title")}</h2>
      <button class="btn icon ghost" onclick={() => (app.view = "tracks")} aria-label={t("planner.close")} title={t("planner.close")}><X size={15} /></button>
    </div>
    <p class="sub pool">{set?.name} · {t("planner.pool", { count: pool, minutes: poolMinutes })}</p>

    <div class="group">
      <span class="eyebrow">{t("planner.order.title")}</span>
      <div class="seg">
        <button class:on={keepOrder} onclick={() => (keepOrder = true)} title={t("planner.order.mineHint")}>{t("planner.order.mine")}</button>
        <button class:on={!keepOrder} onclick={() => (keepOrder = false)} title={t("planner.order.suggestHint")}>{t("planner.order.suggest")}</button>
      </div>
    </div>
    <div class="group">
      <span class="eyebrow">{t("planner.energy")}</span>
      <div class="seg">
        {#each CURVES as [v, label]}
          <button class:on={curve === v} onclick={() => (curve = v)}>{t(label)}</button>
        {/each}
      </div>
    </div>
    <div class="group">
      <span class="eyebrow">{t("planner.level")}</span>
      <div class="seg">
        {#each LEVELS as [v, label, hint]}
          <button class:on={level === v} onclick={() => (level = v)} title={t(hint)}>{t(label)}</button>
        {/each}
      </div>
    </div>
    <div class="group">
      <span class="eyebrow">{t("planner.cues")}</span>
      <div class="seg">
        <button class:on={cueMode === "only"} onclick={() => (cueMode = "only")} title={t("planner.cueModes.onlyHint")}>{t("planner.cueModes.only")}</button>
        <button class:on={cueMode === "hot"} onclick={() => (cueMode = "hot")} title={t("planner.cueModes.hotHint")}>{t("planner.cueModes.hot")}</button>
        <button class:on={cueMode === "memory"} onclick={() => (cueMode = "memory")} title={t("planner.cueModes.memoryHint")}>{t("planner.cueModes.memory")}</button>
      </div>
    </div>
    <label class="group len" class:off={keepOrder} title={keepOrder ? t("planner.lengthKeepHint") : t("planner.lengthAllHint")}>
      <span class="eyebrow">{t("planner.lengthShort")}</span>
      <span class="slider">
        <input type="range" min="0" max={lenMax} step="5" bind:value={minutes} disabled={keepOrder} style:--p="{(minutes / lenMax) * 100}%" />
        <span class="readout">{minutes === 0 ? t("planner.all") : t("common.minutes", { count: minutes })}</span>
      </span>
    </label>

    <p class="hint">
      {keepOrder ? t("planner.keepIntro") : t("planner.suggestIntro")}
      {t(LEVELS.find((l) => l[0] === level)?.[2] ?? "planner.levels.beginnerHint")}
    </p>

    <div class="sfoot">
      {#if backups > 0}
        <button class="btn ghost" onclick={restore} title={t("planner.restoreHint")}><Undo2 size={14} /> {t("planner.restore", { n: backups })}</button>
      {/if}
      <button class="btn primary lg run" onclick={run} disabled={busy || pool < 2}>
        {#if busy && !plan}<LoaderCircle size={15} class="spin" /> {t("planner.computing")}{:else}<Sparkles size={15} /> {plan ? t("planner.replan") : t("planner.plan")}{/if}
      </button>
    </div>
  </aside>

  <div class="result">
    <div class="viewbar">
      <div class="seg">
        <button class="on">{t("planner.editor.plan")}</button>
        <button onclick={() => setView("mix")} disabled={!mixData}>{t("planner.editor.mix")}</button>
      </div>
    </div>
    {#if mixData}
      <div class="mixbar">
        <button class="btn" onclick={togglePlay} title={t("planner.mix.playHint")}>
          {#if ed.playing}<Pause size={14} /> {t("planner.mix.pause")}{:else}<Play size={13} fill="currentColor" /> {ed.position > 0.5 ? t("planner.mix.resume") : t("planner.mix.play")}{/if}
        </button>
        <div class="strip">
          <MixStrip timeline={mixData.timeline} titles={mixData.doc.tracks.map((x) => x.title)} position={ed.position} onseek={seekTo} />
        </div>
      </div>
      {#if warnings.length}
        <ul class="mixwarn">
          {#each warnings as w}<li><TriangleAlert size={12} /> {w}</li>{/each}
        </ul>
      {/if}
    {:else if ed.busy}
      <p class="sub mixload"><LoaderCircle size={13} class="spin" /> {t("planner.mix.loading")}</p>
    {/if}
    {#if !plan}
      <div class="empty">
        <Route size={28} />
        {#if pool < 2}
          <p>{t("planner.emptyNoTracks")}</p>
        {:else}
          <p>{t("planner.emptyIntro", { count: pool })}</p>
        {/if}
      </div>
    {:else}
      <div class="rhead">
        <span class="score readout" class:warn={score < 70} style:--p="{score}%">{score}</span>
        <div class="rtitle">
          <h3>
            {keepOrder ? t("planner.yourOrder") : t("planner.suggestedOrder")}
            <span class="sub">{t("common.tracks", { count: plan.tracks.length })} · {time(plan.totalSeconds)}{#if plan.leftOut.length} · {t("planner.leftOut", { count: plan.leftOut.length })}{/if}</span>
          </h3>
          <span class="sub">
            {t("planner.harmony", { ok: counts.ok, count: plan.transitions.length })} · {t("planner.tempoRange", { pitch: maxPitch.toFixed(0) })}{#if counts.boost} · {t("planner.boosts", { count: counts.boost })}{/if}{#if counts.warn} · {t("planner.hardOnes", { count: counts.warn })}{/if}
          </span>
        </div>
        {#if waiting}
          <span class="waiting"><LoaderCircle size={14} class="spin" /> {t("planner.structure.waiting", { count: waiting.length })}</span>
          <button class="btn ghost" onclick={() => (skipWait = true)}>{t("planner.structure.skip")}</button>
        {:else if set && structure.stale.has(set.id) && !busy}
          <button class="btn primary" onclick={async () => { applied = false; await run(); await apply(); }}>
            <Sparkles size={15} /> {t("planner.structure.reapply")}
          </button>
        {:else}
          <button class="btn primary" onclick={apply} disabled={busy || applied}>
            {#if applied}<Check size={15} /> {t("planner.saved")}{:else}<Check size={15} /> {keepOrder ? t("planner.saveCues") : t("planner.applyAll")}{/if}
          </button>
        {/if}
      </div>

      <div class="bars" role="img" aria-label={t("planner.energyBars")}>
        {#each plan.tracks as pt, i (pt.trackId)}
          {@const end = i + 1 < plan.tracks.length ? plan.tracks[i + 1].start : plan.totalSeconds}
          <button
            class="bar"
            class:sel={app.selectedTrack === pt.trackId}
            style:flex-grow={Math.max(1, end - pt.start)}
            style:--k={keyColor(pt.key)}
            style:--h="{(pt.energy / 10) * 100}%"
            style:--t="{(pt.target / 10) * 100}%"
            title={t("planner.barHint", { title: title(pt.trackId), key: pt.key || "?", energy: pt.energy.toFixed(1), target: pt.target.toFixed(1) })}
            onclick={() => app.selectTrack(pt.trackId)}
          ><span class="fill"></span><i></i></button>
        {/each}
      </div>

      <div class="list">
        {#each plan.tracks as pt, i (pt.trackId)}
          <div class="track" class:sel={app.selectedTrack === pt.trackId}>
            <span class="readout pos">{i + 1}</span>
            <button class="name" onclick={() => app.selectTrack(pt.trackId)}>
              <span class="tt">{title(pt.trackId)}</span><span class="ar">{artist(pt.trackId)}</span>
            </button>
            <span class="readout at" title={t("planner.startInSet")}>{time(pt.start)}</span>
            <span class="readout en" title={t("planner.energy")}>E {pt.energy.toFixed(1)}</span>
            <span class="readout bpm">{pt.bpm.toFixed(2)}</span>
            <span class="keypill" style:--k={keyColor(pt.key)}>{pt.key || "?"}</span>
            {#if pt.downbeatShift}<span class="shift" title={t("library.structure.shift", { count: pt.downbeatShift })}>{t("planner.structure.shiftBadge", { count: pt.downbeatShift })}</span>{/if}
          </div>
          {#if plan.transitions[i]}
            {@const tr = plan.transitions[i]}
            {@const k = kind(tr)}
            <div class="trans {k}">
              <button class="chip" onclick={() => (open = open === i ? null : i)} aria-expanded={open === i} title={t("planner.transHint", { relation: relation(tr.keyRelation), pitch: `${tr.pitchPercent > 0 ? "+" : ""}${tr.pitchPercent.toFixed(1)}`, energy: `${tr.energyStep > 0 ? "+" : ""}${tr.energyStep.toFixed(1)}` })}>
                {#if k === "ok"}<Check size={13} />{:else if k === "boost"}<TrendingUp size={13} />{:else}<TriangleAlert size={13} />{/if}
                <span>{pt.key || "?"} → {plan.tracks[i + 1].key || "?"}</span>
                <span>·</span><span>{bpmStep(i)}</span>
                <span>·</span><span>{k === "boost" ? t("planner.relation.plus2") : k === "warn" ? warnText(tr) : t("planner.bars", { count: tr.bars })}</span>
              </button>
              <span class="tech" style:--c={TECH_COLOR[tr.technique] ?? "var(--text-2)"}>{tr.techniqueName}</span>
              <span class="from">{t("planner.fromTime", { time: cueTime(tr.startAtMs) })}</span>
              <button class="prev" class:on={playingIdx === i} onclick={() => preview(i)} disabled={mixIndex(tr) < 0} title={mixIndex(tr) < 0 ? previewBlock(tr) : t("planner.previewHint")} aria-label={t("planner.preview")}>
                {#if playingIdx === i}<Square size={10} fill="currentColor" />{:else}<Play size={10} fill="currentColor" />{/if}
              </button>
            </div>
            {#if open === i}
              <ul class="tips">
                {#each tr.tips as tip}<li>{tip}</li>{/each}
                <li class="marks">
                  <span>{t("planner.inTrack", { title: title(tr.from) })}</span>
                  {#each tr.aMarks as [ms, label]}<span class="mk">{cueTime(ms)} {label}</span>{/each}
                </li>
                <li class="marks">
                  <span>{t("planner.inTrack", { title: title(tr.to) })}</span>
                  {#each tr.bMarks as [ms, label]}<span class="mk">{cueTime(ms)} {label}</span>{/each}
                </li>
              </ul>
            {/if}
          {/if}
        {/each}
      </div>
    {/if}
  </div>
  {/if}
</section>

<style>
  .viewbar {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-bottom: 8px;
  }
  .viewbar .seg > button {
    height: 28px;
    padding: 0 14px;
    font-size: 12px;
  }
  .mixbar {
    display: flex;
    align-items: flex-start;
    gap: 12px;
    margin-bottom: 10px;
  }
  .mixbar .btn {
    flex: none;
    margin-top: 10px;
  }
  .mixbar .strip {
    flex: 1;
    min-width: 0;
  }
  .mixwarn {
    list-style: none;
    margin: 0 0 10px;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 12px;
    color: var(--warn, var(--text-2));
  }
  .mixwarn li {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .mixload {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .planner.mixview {
    padding: 8px 14px 10px;
  }
  .planner {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    gap: 16px;
    padding: 4px 28px 16px;
  }
  .settings {
    flex: none;
    width: 330px;
    display: flex;
    flex-direction: column;
    gap: 16px;
    padding: 18px 18px 18px;
    background: var(--surface-2);
    border-radius: 14px;
    overflow-y: auto;
  }
  .shead {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin: -4px -6px -10px 0;
  }
  h2 {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0;
    font-size: 16px;
    font-weight: 600;
  }
  h2 :global(svg) {
    color: var(--accent);
  }
  .sub {
    font-size: 12px;
    color: var(--text-3);
  }
  .pool {
    margin: 0;
  }
  .group {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .group .seg {
    display: flex;
  }
  .group .seg > button {
    flex: 1;
    padding: 0 4px;
    height: 30px;
    font-size: 12px;
    white-space: nowrap;
  }
  .len.off {
    opacity: 0.4;
  }
  .slider {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .slider .readout {
    min-width: 52px;
    text-align: right;
    font-size: 15px;
  }
  input[type="range"] {
    flex: 1;
    height: 4px;
    margin: 0;
    appearance: none;
    -webkit-appearance: none;
    border-radius: 2px;
    background: linear-gradient(to right, var(--accent) var(--p), var(--surface-3) var(--p));
  }
  input[type="range"]::-webkit-slider-thumb {
    -webkit-appearance: none;
    width: 14px;
    height: 14px;
    border-radius: 50%;
    background: var(--text);
    box-shadow: 0 1px 4px rgb(0 0 0 / 0.5);
  }
  .hint {
    margin: 0;
    font-size: 12px;
    line-height: 1.5;
    color: var(--text-3);
  }
  .sfoot {
    margin-top: auto;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .run {
    justify-content: center;
    width: 100%;
  }
  .result {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 14px;
    overflow-y: auto;
  }
  .empty {
    margin: auto;
    max-width: 480px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    color: var(--text-2);
    line-height: 1.5;
    text-align: center;
  }
  .empty :global(svg) {
    color: var(--text-3);
  }
  .empty p {
    margin: 0;
  }
  .rhead {
    display: flex;
    align-items: center;
    gap: 14px;
    flex: none;
  }
  .score {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 48px;
    height: 48px;
    border-radius: 50%;
    font-size: 19px;
    color: var(--success);
    --ring: var(--success);
    background:
      radial-gradient(closest-side, var(--surface-1) calc(100% - 3px), transparent calc(100% - 2px)),
      conic-gradient(var(--ring) var(--p), var(--surface-3) var(--p));
  }
  .score.warn {
    color: var(--warning);
    --ring: var(--warning);
  }
  .rtitle {
    flex: 1;
    min-width: 0;
  }
  h3 {
    display: flex;
    align-items: baseline;
    gap: 10px;
    margin: 0 0 2px;
    font-size: 16px;
    font-weight: 600;
  }
  h3 .sub {
    font-weight: 400;
  }
  .rtitle > .sub {
    color: var(--text-2);
  }
  .bars {
    flex: none;
    display: flex;
    align-items: flex-end;
    gap: 3px;
    height: 60px;
  }
  .bar {
    position: relative;
    flex-basis: 0;
    min-width: 4px;
    height: 100%;
    padding: 0;
    border: 0;
    background: none;
    display: flex;
    align-items: flex-end;
  }
  .fill {
    width: 100%;
    height: var(--h);
    border-radius: 3px 3px 1px 1px;
    background: color-mix(in srgb, var(--k) 62%, var(--surface-1));
  }
  .bar:hover .fill,
  .bar.sel .fill {
    background: var(--k);
  }
  /* Target energy of the curve at this track. */
  .bar i {
    position: absolute;
    left: 0;
    right: 0;
    bottom: var(--t);
    border-top: 2px dotted rgb(255 255 255 / 0.3);
    pointer-events: none;
  }
  .list {
    background: var(--surface-2);
    border-radius: 14px;
    padding: 10px 14px 12px;
  }
  .track {
    display: grid;
    grid-template-columns: 22px minmax(0, 1fr) auto 46px 58px 42px;
    gap: 12px;
    align-items: center;
    height: 44px;
    padding: 0 8px 0 0;
    border-radius: 8px;
  }
  .track.sel {
    background: var(--surface-3);
  }
  .pos {
    color: var(--text-3);
    text-align: right;
    font-size: 13px;
  }
  .name {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    min-width: 0;
    border: 0;
    background: none;
    padding: 0;
    text-align: left;
  }
  .tt {
    font-size: 13.5px;
    font-weight: 500;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 100%;
  }
  .ar {
    font-size: 12px;
    color: var(--text-3);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 100%;
  }
  .at,
  .en {
    color: var(--text-3);
    font-size: 13px;
    text-align: right;
  }
  .bpm {
    text-align: right;
    font-size: 15px;
  }
  .trans {
    --c: var(--success);
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0 0 0 34px;
    padding: 2px 0 2px 12px;
    border-left: 2px solid var(--c);
    font-size: 12px;
  }
  .trans.boost {
    --c: var(--accent);
  }
  .trans.warn {
    --c: var(--warning);
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 22px;
    padding: 0 10px;
    border: 0;
    border-radius: 11px;
    background: color-mix(in srgb, var(--c) 12%, transparent);
    color: var(--c);
    font-size: 12px;
    font-weight: 500;
    white-space: nowrap;
  }
  .chip:hover {
    background: color-mix(in srgb, var(--c) 20%, transparent);
  }
  .tech {
    height: 22px;
    display: inline-flex;
    align-items: center;
    padding: 0 9px;
    border-radius: 11px;
    background: var(--surface-3);
    color: var(--c);
    font-size: 11.5px;
    font-weight: 500;
    white-space: nowrap;
  }
  .from {
    color: var(--text-3);
    font-family: var(--font-readout);
    font-size: 13px;
  }
  .prev {
    flex: none;
    width: 22px;
    height: 22px;
    border-radius: 50%;
    border: 0;
    background: var(--surface-3);
    color: var(--text-2);
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .prev:hover,
  .prev.on {
    color: var(--on-accent);
    background: var(--accent);
  }
  .tips {
    margin: 4px 0 8px 48px;
    padding: 8px 12px;
    list-style: none;
    background: var(--surface-1);
    border-radius: 8px;
    font-size: 12px;
    line-height: 1.6;
    color: var(--text-2);
  }
  .marks {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .mk {
    font-family: var(--font-readout);
    font-size: 13px;
    color: var(--text);
    background: var(--surface-3);
    border-radius: 4px;
    padding: 0 6px;
  }
  .waiting {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--text-2);
    font-size: 12px;
  }
  .shift {
    padding: 1px 6px;
    border-radius: 6px;
    background: var(--accent-soft);
    color: var(--accent);
    font-size: 11px;
    white-space: nowrap;
  }
</style>
