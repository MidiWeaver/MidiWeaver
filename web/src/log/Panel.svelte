<!-- What the engine receives and sends, as it goes. At the bottom of the page, or
  all of it on a phone. -->
<script lang="ts">
  import type { Snippet } from "svelte";
  import { MediaQuery } from "svelte/reactivity";
  import Icon from "../Icon.svelte";
  import { KINDS, type Made, PI, gapText, heldText, linesOf, textOf } from "../lib/log";
  import { LOWEST, type Log } from "../lib/log.svelte";
  import { preferences } from "../lib/prefs.svelte";
  import Lines from "./Lines.svelte";

  interface Props {
    log: Log;
    /** What takes the place of its title. */
    tabs?: Snippet;
  }
  const { log, tabs }: Props = $props();
  const w = $derived(preferences.words);
  const l = $derived(w.log);
  const phone = new MediaQuery("max-width: 600px");
  let isFiltering = $state(false);
  let copied = $state<"" | "copied" | "notCopied">("");

  /** Its own name for a device that is both an input and an output. */
  const nameOf = (device: string) =>
    device === PI ? (log.isLocked ? w.builtIn : "Raspberry Pi") : device.replace(/^\w+ /, "");
  const labelOf = (device: string) =>
    device !== PI && log.isAway(device) ? l.unplugged(nameOf(device)) : nameOf(device);
  const made = $derived.by((): Made => {
    void log.wanted;
    void w;
    return new WeakMap();
  });
  const lines = $derived(linesOf(log.blocks, log.wanted, w, made));
  const outputs = $derived(log.outputs.filter((device) => log.shown.includes(device)));
  const held = $derived(heldText(log.held, outputs.map(nameOf), w));
  const time = (at: number) => w.clock(log.timeOf(at));
  const channels = Array.from({ length: 16 }, (_, at) => at + 1);

  /** Drawing them all each time would be too much for a phone: the next ones come
   * when one goes down to them. */
  const SOME = 80;
  let most = $state(SOME);
  function onscroll({ currentTarget }: UIEvent & { currentTarget: HTMLElement }) {
    const { scrollTop, clientHeight, scrollHeight } = currentTarget;
    if (scrollTop === 0) most = SOME;
    else if (scrollTop + 2 * clientHeight > scrollHeight && most < lines.length) most += SOME;
  }

  /** On a phone, a list of choices instead of the buttons. */
  const groups = $derived({ all: log.devices, in: log.inputs, out: log.outputs });
  const choice = $derived.by(() => {
    const shown = `${log.shown}`;
    const group = Object.entries(groups).find(([, devices]) => `${devices}` === shown);
    return group?.[0] ?? (log.shown.length === 1 ? log.shown[0] : "some");
  });
  const choose = (to: string) => log.show(groups[to as keyof typeof groups] ?? [to]);

  async function copy() {
    const text = textOf(lines, nameOf, time, w);
    copied = (await write(text)) ? "copied" : "notCopied";
    setTimeout(() => (copied = ""), 1500);
  }
  /** Returns whether the browser accepts. */
  async function write(text: string): Promise<boolean> {
    // Only for a page that came by HTTPS, which is not that of a Pi.
    if (isSecureContext) {
      return navigator.clipboard.writeText(text).then(
        () => true,
        () => false,
      );
    }
    const before = document.activeElement;
    const area = document.createElement("textarea");
    area.value = text;
    area.style.position = "fixed";
    area.style.opacity = "0";
    document.body.append(area);
    area.select();
    const isDone = document.execCommand("copy");
    area.remove();
    if (before instanceof HTMLElement) before.focus({ preventScroll: true });
    return isDone;
  }

  let panel = $state<HTMLElement>();
  function drag(event: PointerEvent & { currentTarget: HTMLElement }) {
    const handle = event.currentTarget;
    const bottom = panel?.getBoundingClientRect().bottom ?? innerHeight;
    handle.setPointerCapture(event.pointerId);
    handle.onpointermove = ({ clientY }) => log.resize(bottom - clientY);
    handle.onlostpointercapture = () => (handle.onpointermove = null);
  }
  function press(event: KeyboardEvent) {
    const step = { ArrowUp: 24, ArrowDown: -24 }[event.key];
    if (!step) return;
    event.preventDefault();
    log.resize(log.height + step);
  }
</script>

{#snippet chip(device: string)}
  <button class="plain" aria-pressed={log.shown.includes(device)} onclick={() => log.flip(device)}>
    {labelOf(device)}
  </button>
{/snippet}
{#snippet filters()}
  <button class="plain filters" aria-expanded={isFiltering} onclick={() => (isFiltering = !isFiltering)}>
    <Icon name="funnel" size={18} />{log.filters ? l.filtersOn(log.filters) : l.filters}
  </button>
{/snippet}
{#snippet actions()}
  <div class="actions">
    <button class="plain" aria-pressed={log.isPaused} onclick={() => log.pause()}>
      {log.isPaused ? l.resume(log.fresh) : l.pause}
    </button>
    <button class="plain" onclick={() => log.clear()}>{l.clear}</button>
    <button class="plain" disabled={!lines.length} onclick={copy}>{copied ? l[copied] : l.copy}</button>
  </div>
{/snippet}

<section
  class={{ phone: phone.current }}
  aria-label={l.title}
  bind:this={panel}
  style:height={phone.current ? null : `${log.height}px`}
>
  {#if phone.current}
    <div class="bar">
      <button aria-label={l.close} onclick={() => log.close()}><Icon name="close" /></button>
      <b>{l.title}</b>
    </div>
    <div class="line">
      <select
        class="entry"
        aria-label={l.devices}
        value={choice}
        onchange={({ currentTarget }) => choose(currentTarget.value)}
      >
        {#if choice === "some"}<option value="some">{l.some}</option>{/if}
        <option value="all">{l.all}</option>
        <option value="in">{l.allReceived}</option>
        <option value="out">{l.allSent}</option>
        {#each log.devices as device (device)}
          <option value={device}>{log.inputs.includes(device) ? l.from : l.to} {labelOf(device)}</option>
        {/each}
      </select>
      {@render filters()}
    </div>
  {:else}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
    <div
      class="edge"
      role="separator"
      aria-orientation="horizontal"
      aria-label={l.height}
      aria-valuenow={log.height}
      aria-valuemin={LOWEST}
      tabindex="0"
      onpointerdown={drag}
      onkeydown={press}
    ></div>
    <div class="line head">
      {#if tabs}{@render tabs()}{:else}<b class="title">{l.title}</b>{/if}
      <span class="held">{held}</span>
      {@render actions()}
      <button class="plain close" aria-label={l.close} onclick={() => log.close()}>
        <Icon name="close" />
      </button>
    </div>
    <div class="line">
      {#if log.inputs.length}
        <div class="group" role="group" aria-label={l.receivedFrom}>
          <span class="small">{l.receivedFrom}</span>
          {#each log.inputs as device (device)}{@render chip(device)}{/each}
        </div>
      {/if}
      {#if log.outputs.length}
        <div class="group" role="group" aria-label={l.sentTo}>
          <span class="small">{l.sentTo}</span>
          {#each log.outputs as device (device)}{@render chip(device)}{/each}
        </div>
      {/if}
      {@render filters()}
    </div>
  {/if}
  {#if isFiltering}
    <div class="line">
      <div class="group" role="group" aria-label={l.show}>
        <span class="small">{l.show}</span>
        {#each KINDS as kind (kind)}
          <button
            class="plain"
            aria-pressed={!log.hidden.includes(kind)}
            onclick={() => log.flipKind(kind)}>{l.kinds[kind]}</button
          >
        {/each}
      </div>
      <label class="group">
        {l.channel}
        <select class="entry" bind:value={log.channel}>
          <option value={null}>{l.everyChannel}</option>
          {#each channels as channel (channel)}<option value={channel}>{channel}</option>{/each}
        </select>
      </label>
    </div>
  {/if}
  {#if phone.current && held}<div class="line held">{held}</div>{/if}
  <div class="lines" {onscroll}>
    {#if lines.length}
      <Lines lines={lines.slice(0, most)} narrow={phone.current} {nameOf} {time} gap={(gap) => gapText(gap, w)} />
    {:else}
      <p>{!log.shown.length ? l.noDevice : log.blocks.length ? l.noMatch : l.nothing}</p>
    {/if}
  </div>
  {#if phone.current}{@render actions()}{/if}
</section>

<style>
  section {
    position: relative;
    max-height: calc(100vh - 120px);
    display: flex;
    flex-direction: column;
    background: var(--card);
  }

  section > :global(*) {
    flex: none;
  }

  .edge {
    position: absolute;
    top: -7px;
    left: 0;
    right: 0;
    z-index: 2;
    height: 14px;
    cursor: ns-resize;
    touch-action: none;
  }

  /* What shows that one can take it. */
  .edge::after {
    content: "";
    position: absolute;
    top: 10px;
    left: calc(50% - 20px);
    width: 40px;
    height: 4px;
    border-radius: 2px;
    background: var(--line);
  }

  .line {
    padding: 0 28px 10px;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 20px;
  }

  .head {
    padding-top: 14px;
    gap: 8px;
  }

  .title {
    font-size: 20px;
  }

  .held {
    flex: 1 1 160px;
    min-width: 0;
    margin: 0 12px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .group,
  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }

  .plain {
    font-weight: 500;
  }

  .plain[aria-pressed="true"] {
    background: var(--ink);
    color: var(--on-ink);
  }

  .close {
    padding: 0 10px;
    display: grid;
    place-items: center;
  }

  .filters {
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .lines {
    flex: 1 1 0;
    min-height: 0;
    overflow: auto;
    overscroll-behavior: contain;
  }

  p {
    margin: 0;
    padding: 10px 28px 20px;
    color: var(--ink-2);
  }

  .phone {
    position: fixed;
    inset: 0;
    z-index: 10;
    max-height: none;
  }

  .phone .bar {
    padding: 8px 16px;
    display: flex;
    align-items: center;
    gap: 12px;
    background: var(--bar);
    color: var(--on-bar);
    font-size: 20px;
  }

  .bar button {
    width: 44px;
    height: 44px;
    display: grid;
    place-items: center;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: transparent;
    color: inherit;
  }

  .phone .line {
    padding: 0 16px 10px;
    gap: 8px;
  }

  .phone .bar + .line {
    padding-top: 10px;
  }

  .phone .line > .entry {
    flex: 1;
    width: auto;
    min-width: 0;
  }

  .phone .held {
    flex: none;
    margin: 0;
    display: block;
  }

  .phone .lines {
    border-top: 1px solid var(--line);
  }

  .phone .actions {
    padding: 10px 16px;
    border-top: 1px solid var(--line);
  }

  .phone .actions button {
    flex: 1;
  }
</style>
