<script lang="ts">
  import { Ban, Check, ChevronDown, CircleCheck, CircleX, LoaderCircle, MessageSquarePlus, Send, Sparkles, Square, Wrench, X } from "@lucide/svelte";
  import { tick } from "svelte";
  import type { AssistantPreview } from "./api";
  import { assistant, toolLabel, type Part } from "./assistant.svelte";
  import { chatMarkdown } from "./chatMarkdown";
  import { keyColor } from "./format";
  import { t, type Key } from "./i18n.svelte";
  import { app } from "./state.svelte";

  let input = $state("");
  let scroller = $state<HTMLDivElement>();
  let box = $state<HTMLTextAreaElement>();

  const st = $derived(assistant.status);
  const loggedOut = $derived(!!st?.auth && JSON.stringify(st.auth).includes("unauthenticated"));
  const installing = $derived(st?.installing != null || app.jobs.some((j) => j.phase === "assistant" && j.state === "running"));

  // Keep the newest message in view while the answer streams in.
  $effect(() => {
    void assistant.messages.length;
    const last = assistant.messages[assistant.messages.length - 1];
    void last?.parts.length;
    void (last?.parts[last.parts.length - 1] as { text?: string } | undefined)?.text;
    tick().then(() => scroller?.scrollTo({ top: scroller.scrollHeight }));
  });

  function title(id: number) {
    const tr = app.trackById.get(id);
    return tr ? `${tr.artist ? tr.artist + " – " : ""}${tr.title}` : undefined;
  }

  function send() {
    if (!input.trim() || assistant.busy) return;
    assistant.send(input);
    input = "";
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === "Enter" && !e.shiftKey && !e.isComposing) {
      e.preventDefault();
      send();
    }
  }

  /** [#id] links in answers: show the track in the library. */
  function onClick(e: MouseEvent) {
    const b = (e.target as HTMLElement).closest<HTMLElement>("[data-track]");
    if (!b) return;
    showTrack(Number(b.dataset.track));
  }

  function showTrack(id: number) {
    if (!app.isLibrary || !app.trackById.has(id) || app.studio) return;
    app.select({ kind: "all" });
    app.selectTrack(id);
  }

  function toolText(name: string) {
    const k = toolLabel(name);
    const key = `assistant.tool.${k}` as Key;
    const v = t(key);
    return v === key ? k : v;
  }

  function heading(p: AssistantPreview) {
    const a = p.action;
    if (a.kind === "create") return t(a.asSet ? "assistant.confirm.createSet" : "assistant.confirm.createPlaylist", { name: p.name });
    return t(`assistant.confirm.${a.kind}` as Key, { name: p.name });
  }

  /** Energy of the proposed tracks as a small line (1..10). */
  function spark(p: AssistantPreview): string {
    const e = p.tracks.map((tr) => tr.energy);
    if (e.filter((x) => x != null).length < 2) return "";
    const w = 100 / Math.max(1, e.length - 1);
    return e
      .map((x, i) => (x == null ? null : `${(i * w).toFixed(1)},${(22 - ((x - 1) / 9) * 20).toFixed(1)}`))
      .filter(Boolean)
      .join(" ");
  }

  function startDrag(e: PointerEvent) {
    const x0 = e.clientX;
    const w0 = assistant.width;
    const move = (ev: PointerEvent) => assistant.setWidth(w0 + (x0 - ev.clientX));
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  }

  /** Plan usage from the adapter: the 5-hour and weekly meters. */
  const usage = $derived.by(() => {
    const pools = (assistant.quota as { pools?: { poolId: string; meters: { meterId: string; usedPercent: number }[] }[] } | null)?.pools;
    const meters = pools?.find((p) => p.poolId === "plan")?.meters ?? [];
    const five = meters.find((m) => m.meterId === "five_hour")?.usedPercent;
    const week = meters.find((m) => m.meterId === "seven_day")?.usedPercent;
    return five != null && week != null ? t("assistant.quota", { five: Math.round(five), week: Math.round(week) }) : "";
  });

  const examples: Key[] = ["assistant.examples.one", "assistant.examples.two", "assistant.examples.three"];

  $effect(() => {
    if (assistant.ready) tick().then(() => box?.focus());
  });
</script>

{#snippet confirmCard(p: Extract<Part, { kind: "confirm" }>)}
  <div class="card" class:done={p.state !== "waiting"}>
    <div class="card-head">
      <span>{heading(p.preview)}</span>
      <span class="dim readout">{p.preview.tracks.length}</span>
    </div>
    {#if spark(p.preview)}
      <svg class="spark" viewBox="0 0 100 24" preserveAspectRatio="none"><polyline points={spark(p.preview)} /></svg>
    {/if}
    <ol class="rows">
      {#each p.preview.tracks as tr, i (i)}
        <li>
          <button class="row" onclick={() => showTrack(tr.id)} title={t("assistant.showTrack")}>
            <span class="name">{tr.title}<span class="dim"> · {tr.artist}</span></span>
            <span class="readout" style:color={keyColor(tr.key)}>{tr.key}</span>
            <span class="readout dim">{Math.round(tr.bpm)}</span>
            <span class="readout dim">{tr.energy != null ? Math.round(tr.energy) : "–"}</span>
          </button>
        </li>
      {/each}
    </ol>
    {#if p.state === "waiting"}
      <div class="card-actions">
        <button class="btn primary" onclick={() => assistant.answer(p.id, true)}><Check size={14} /> {t("assistant.confirm.approve")}</button>
        <button class="btn ghost" onclick={() => assistant.answer(p.id, false)}>{t("assistant.confirm.decline")}</button>
      </div>
    {:else}
      <div class="card-state" class:ok={p.state === "applied"}>
        {#if p.state === "applied"}<CircleCheck size={13} />{:else}<CircleX size={13} />{/if}
        {t(`assistant.confirm.${p.state}` as Key)}
      </div>
    {/if}
  </div>
{/snippet}

<aside class="panel" style:width="{assistant.width}px">
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="grip" onpointerdown={startDrag}></div>
  <header data-tauri-drag-region>
    <span class="ttl"><Sparkles size={14} /> {t("assistant.title")}</span>
    {#if assistant.pickers.length === 0}<span class="agent dim">Claude</span>{/if}
    {#each assistant.pickers as pk (pk.id)}
      {@const cur = pk.options.find((o) => o.value === pk.current)}
      <label class="pick" title="{pk.name}{cur?.description ? ` · ${cur.description}` : ''}">
        <select value={pk.current} onchange={(e) => assistant.choose(pk.id, (e.target as HTMLSelectElement).value)} aria-label={pk.name}>
          {#each pk.options as o (o.value)}<option value={o.value} title={o.description}>{o.name || o.value}</option>{/each}
        </select>
        <ChevronDown size={11} />
      </label>
    {/each}
    <span class="spacer"></span>
    <button class="btn ghost icon" title={t("assistant.newChat")} onclick={() => assistant.reset()} disabled={assistant.messages.length === 0}>
      <MessageSquarePlus size={15} />
    </button>
    <button class="btn ghost icon" title={t("assistant.close")} onclick={() => assistant.toggle(false)}><X size={15} /></button>
  </header>

  {#if st && !assistant.ready}
    <div class="setup">
      <h3>{t("assistant.setup.title")}</h3>
      <p class="dim">{t("assistant.setup.intro")}</p>
      <ul class="checks">
        <li class:ok={st.node}>{#if st.node}<CircleCheck size={14} />{:else}<CircleX size={14} />{/if} {t("assistant.setup.node")}{#if !st.node}<small>{t("assistant.setup.nodeHint")}</small>{/if}</li>
        <li class:ok={st.claude}>{#if st.claude}<CircleCheck size={14} />{:else}<CircleX size={14} />{/if} {t("assistant.setup.claude")}{#if !st.claude}<small>{t("assistant.setup.claudeHint")}</small>{/if}</li>
        <li class:ok={st.adapter}>{#if st.adapter}<CircleCheck size={14} />{:else}<CircleX size={14} />{/if} {t("assistant.setup.adapter")}</li>
      </ul>
      <div class="setup-actions">
        {#if !st.adapter && st.node}
          <button class="btn primary" onclick={() => assistant.install()} disabled={installing}>
            {#if installing}<LoaderCircle size={14} class="spin" /> {t("assistant.setup.installing")}{:else}{t("assistant.setup.install")}{/if}
          </button>
        {/if}
        <button class="btn ghost" onclick={() => assistant.refresh()}>{t("assistant.setup.check")}</button>
      </div>
      {#if assistant.error}<p class="err">{assistant.error}</p>{/if}
    </div>
  {:else}
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div class="msgs" bind:this={scroller} onclick={onClick}>
      {#if assistant.messages.length === 0}
        <div class="empty">
          <p class="dim">{t("assistant.empty")}</p>
          {#each examples as ex (ex)}
            <button class="example" onclick={() => ((input = t(ex)), box?.focus())}>{t(ex)}</button>
          {/each}
        </div>
      {/if}
      {#each assistant.messages as m, i (i)}
        <div class="msg {m.role}">
          {#each m.parts as p, j (j)}
            {#if p.kind === "text"}
              {#if m.role === "user"}
                <div class="bubble">{p.text}</div>
              {:else}
                <div class="md">{@html chatMarkdown(p.text, title)}</div>
              {/if}
            {:else if p.kind === "tool"}
              <div class="tool">
                {#if p.status === "completed"}<Wrench size={12} />{:else if p.status === "failed"}<CircleX size={12} />{:else}<LoaderCircle size={12} class="spin" />{/if}
                {toolText(p.name)}
              </div>
            {:else if p.kind === "rejected"}
              <div class="tool rejected"><Ban size={12} /> {t("assistant.rejected", { title: p.title })}</div>
            {:else if p.kind === "confirm"}
              {@render confirmCard(p)}
            {/if}
          {/each}
        </div>
      {/each}
      {#if assistant.busy}
        <div class="working dim"><LoaderCircle size={13} class="spin" /> {assistant.phase === "connecting" ? t("assistant.connecting") : t("assistant.working")}</div>
      {/if}
      {#if loggedOut}<p class="err">{t("assistant.notLoggedIn")}</p>{/if}
      {#if assistant.error}<p class="err">{assistant.error}</p>{/if}
    </div>

    <div class="composer">
      <textarea bind:this={box} bind:value={input} onkeydown={onKey} rows="2" placeholder={t("assistant.placeholder")} disabled={!assistant.ready}></textarea>
      {#if assistant.busy}
        <button class="btn icon" title={t("assistant.stop")} onclick={() => assistant.stop()}><Square size={13} /></button>
      {:else}
        <button class="btn primary icon" title={t("assistant.send")} onclick={send} disabled={!input.trim() || !assistant.ready}><Send size={14} /></button>
      {/if}
    </div>
    {#if usage}<div class="usage dim">{usage}</div>{/if}
  {/if}
</aside>

<style>
  .panel {
    position: relative;
    flex: none;
    display: flex;
    flex-direction: column;
    min-width: 300px;
    margin: 10px 10px 10px 0;
    border-radius: 16px;
    border: 1px solid var(--hairline);
    background: var(--surface-1);
    overflow: hidden;
  }
  .grip {
    position: absolute;
    left: 0;
    top: 0;
    bottom: 0;
    width: 6px;
    cursor: col-resize;
    z-index: 2;
  }
  header {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 10px 10px 10px 16px;
    border-bottom: 1px solid var(--hairline);
  }
  .ttl {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-weight: 600;
    font-size: 13px;
  }
  .ttl :global(svg) {
    color: var(--accent);
  }
  .agent {
    font-size: 11px;
    padding: 2px 7px;
    border-radius: 999px;
    background: var(--surface-2);
  }
  .spacer {
    flex: 1;
  }
  .pick {
    position: relative;
    display: inline-flex;
    align-items: center;
    min-width: 0;
  }
  .pick select {
    appearance: none;
    max-width: 120px;
    height: 24px;
    padding: 0 18px 0 8px;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--surface-2);
    color: var(--text-2);
    font: inherit;
    font-size: 11px;
    text-overflow: ellipsis;
  }
  .pick select:hover,
  .pick select:focus {
    outline: none;
    border-color: var(--accent);
    color: var(--text);
  }
  .pick :global(svg) {
    position: absolute;
    right: 5px;
    pointer-events: none;
    color: var(--text-3);
  }
  .dim {
    color: var(--text-3);
  }
  .msgs {
    flex: 1;
    overflow-y: auto;
    padding: 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
    font-size: 13px;
    line-height: 1.5;
    user-select: text;
  }
  .empty {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .example {
    text-align: left;
    padding: 8px 10px;
    border-radius: var(--r-control);
    border: 1px solid var(--border);
    background: none;
    color: var(--text-2);
    font-size: 12px;
  }
  .example:hover {
    border-color: var(--accent);
    color: var(--text);
  }
  .msg {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .msg.user {
    align-items: flex-end;
  }
  .bubble {
    max-width: 88%;
    padding: 7px 11px;
    border-radius: 12px 12px 4px 12px;
    background: var(--surface-3);
    white-space: pre-wrap;
  }
  .md :global(p) {
    margin: 0 0 6px;
  }
  .md :global(p.h) {
    font-weight: 600;
  }
  .md :global(ul),
  .md :global(ol) {
    margin: 0 0 6px;
    padding-left: 18px;
  }
  .md :global(code) {
    font-family: var(--font-mono, ui-monospace, monospace);
    font-size: 12px;
    padding: 1px 4px;
    border-radius: 4px;
    background: var(--surface-2);
  }
  .md :global(pre) {
    margin: 0 0 6px;
    padding: 8px;
    border-radius: 6px;
    background: var(--surface-2);
    font-size: 12px;
    white-space: pre-wrap;
  }
  .md :global(.trk) {
    padding: 0 5px;
    border: 0;
    border-radius: 4px;
    background: var(--accent-soft);
    color: var(--accent);
    font: inherit;
    font-size: 12px;
    cursor: pointer;
  }
  .tool {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    align-self: flex-start;
    padding: 3px 8px;
    border-radius: 6px;
    background: var(--surface-2);
    color: var(--text-2);
    font-size: 11px;
  }
  .tool.rejected {
    color: var(--text-3);
    background: none;
    border: 1px dashed var(--border);
  }
  .card {
    border: 1px solid rgb(242 163 58 / 0.35);
    border-radius: 10px;
    background: var(--surface-2);
    overflow: hidden;
  }
  .card.done {
    border-color: var(--border);
  }
  .card-head {
    display: flex;
    justify-content: space-between;
    padding: 8px 10px 4px;
    font-weight: 600;
  }
  .spark {
    display: block;
    width: 100%;
    height: 24px;
    padding: 0 10px;
    box-sizing: border-box;
  }
  .spark polyline {
    fill: none;
    stroke: var(--accent);
    stroke-width: 1.5;
    vector-effect: non-scaling-stroke;
  }
  .rows {
    list-style: none;
    margin: 0;
    padding: 2px 4px;
    max-height: 260px;
    overflow-y: auto;
    counter-reset: row;
  }
  .row {
    display: grid;
    grid-template-columns: 1fr 34px 30px 18px;
    gap: 6px;
    width: 100%;
    padding: 3px 6px;
    border: 0;
    border-radius: 4px;
    background: none;
    color: var(--text);
    font-size: 12px;
    text-align: left;
  }
  .row:hover {
    background: var(--surface-3);
  }
  .row .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .card-actions {
    display: flex;
    gap: 6px;
    padding: 8px 10px 10px;
  }
  .card-state {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 10px 8px;
    color: var(--text-3);
    font-size: 12px;
  }
  .card-state.ok {
    color: var(--success);
  }
  .working {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
  }
  .err {
    margin: 0;
    padding: 8px 10px;
    border-radius: 6px;
    background: var(--danger-soft);
    color: #f2c4c5;
    font-size: 12px;
    white-space: pre-wrap;
  }
  .composer {
    display: flex;
    align-items: flex-end;
    gap: 8px;
    padding: 10px;
    border-top: 1px solid var(--hairline);
  }
  textarea {
    flex: 1;
    resize: none;
    max-height: 160px;
    padding: 8px 10px;
    border-radius: var(--r-control);
    border: 1px solid var(--border);
    background: var(--surface-2);
    color: var(--text);
    font: inherit;
    font-size: 13px;
  }
  textarea:focus {
    outline: none;
    border-color: var(--accent);
  }
  .usage {
    padding: 0 12px 8px;
    font-size: 11px;
  }
  .setup {
    padding: 18px 16px;
    display: flex;
    flex-direction: column;
    gap: 10px;
    font-size: 13px;
  }
  .setup h3 {
    margin: 0;
    font-size: 14px;
  }
  .setup p {
    margin: 0;
    line-height: 1.5;
  }
  .checks {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .checks li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    color: var(--danger);
  }
  .checks li.ok {
    color: var(--success);
  }
  .checks small {
    flex-basis: 100%;
    padding-left: 20px;
    color: var(--text-3);
  }
  .setup-actions {
    display: flex;
    gap: 6px;
  }
</style>
