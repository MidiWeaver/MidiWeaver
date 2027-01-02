<!-- The messages of the log, the newest first. -->
<script lang="ts">
  import { SvelteSet } from "svelte/reactivity";
  import Icon from "../Icon.svelte";
  import type { Line } from "../lib/log";
  import { preferences } from "../lib/prefs.svelte";

  interface Props {
    lines: Line[];
    /** A list instead of a table. */
    narrow: boolean;
    nameOf: (device: string) => string;
    time: (at: number) => string;
    gap: (gap: number) => string;
  }
  const { lines, narrow, nameOf, time, gap }: Props = $props();
  const w = $derived(preferences.words);
  const l = $derived(w.log);
  /** Those whose messages are all shown. */
  const opened = new SvelteSet<string>();
  const flip = (id: string) => (opened.has(id) ? opened.delete(id) : opened.add(id));
  const columns = ["time", "gap", "device", "channel", "message", "value"] as const;
</script>

{#snippet device(line: Line)}
  {#if line.follows}<Icon name="follows" size={18} color="var(--tech)" />{/if}
  <span>
    {#if line.by}{line.by}{/if}
    {#if line.to !== null}
      {l.to} <b>{line.to}</b>
    {:else if line.from !== null}
      {l.from} <b>{nameOf(line.from)}</b>
    {/if}
  </span>
{/snippet}
{#snippet message(line: Line)}
  <span class="word">{line.word}</span>
  {#if line.code}<code>{line.code}</code>{/if}
  {#if line.hint}<span class="hint">{line.hint}</span>{/if}
{/snippet}
{#snippet level({ left, width, color }: NonNullable<Line["bar"]>)}
  <span class="track" aria-hidden="true">
    <span style:left="{left}%" style:width="{width}%" style:background={color}></span>
  </span>
{/snippet}
{#snippet more(line: Line)}
  {#if line.details}
    <button class="quiet" aria-expanded={opened.has(line.id)} onclick={() => flip(line.id)}>
      {opened.has(line.id) ? l.fold : l.details}
    </button>
  {/if}
{/snippet}
{#snippet details(line: Line)}
  {#if line.details && opened.has(line.id)}
    <span class="details">{line.details.join(", ")}</span>
  {/if}
{/snippet}

{#if narrow}
  <ul>
    {#each lines as line (line.id)}
      <li class={{ dim: line.dim, follows: line.follows, last: line.last }}>
        <div class="about">
          {@render device(line)}
          {#if line.channel}<span>{w.channel(line.channel)}</span>{/if}
          <span class="end">
            {#if line.first}{time(line.at)} {line.gap === null ? "" : gap(line.gap)}{/if}
          </span>
        </div>
        <div class="says">
          {@render message(line)}
          <span class="end">{line.value}</span>
        </div>
        {#if line.more || line.details}
          <div class="about">{#if line.more}<span>{line.more}</span>{/if}{@render more(line)}</div>
        {/if}
        {#if line.bar}{@render level(line.bar)}{/if}
        {@render details(line)}
      </li>
    {/each}
  </ul>
{:else}
  <table>
    <thead>
      <tr>
        {#each columns as column (column)}<th scope="col" class={column}>{l.columns[column]}</th>{/each}
      </tr>
    </thead>
    <tbody>
      {#each lines as line (line.id)}
        <tr class={{ dim: line.dim, last: line.last }}>
          <td>{line.first ? time(line.at) : ""}</td>
          <td class="tech">{line.gap === null ? "" : gap(line.gap)}</td>
          <td><div class="who">{@render device(line)}</div></td>
          <td>{line.channel}</td>
          <td><div class="says">{@render message(line)}</div></td>
          <td>
            <div class="value">
              {#if line.bar}{@render level(line.bar)}{/if}
              <span class="word">{line.value}</span>
              {#if line.more}<span class="tech">{line.more}</span>{/if}
              {@render more(line)}
            </div>
            {@render details(line)}
          </td>
        </tr>
      {/each}
    </tbody>
  </table>
{/if}

<style>
  table {
    width: 100%;
    min-width: 900px;
    border-collapse: separate;
    border-spacing: 0;
    table-layout: fixed;
    font-variant-numeric: tabular-nums;
  }

  th {
    position: sticky;
    top: 0;
    z-index: 1;
    padding: 4px 12px;
    background: var(--card);
    border-bottom: 1px solid var(--line);
    font-size: 14px;
    font-weight: 500;
    text-align: left;
    color: var(--ink-2);
  }

  th.time {
    width: 142px;
  }

  th.gap {
    width: 90px;
  }

  th.device {
    width: 22%;
  }

  th.channel {
    width: 74px;
  }

  td {
    height: 34px;
    padding: 0 12px;
    overflow-wrap: anywhere;
  }

  :is(th, td):first-child {
    padding-left: 28px;
  }

  tr.last td {
    border-bottom: 1px solid var(--card-track);
  }

  .who,
  .says,
  .value {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .value {
    flex-wrap: wrap;
    gap: 4px 10px;
  }

  .word {
    font-weight: 500;
  }

  code {
    white-space: normal;
  }

  .hint {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .hint,
  .tech,
  .about {
    color: var(--ink-2);
  }

  /* Not sent, or the end of a note. */
  .dim,
  .dim * {
    color: var(--tech);
  }

  .track {
    position: relative;
    width: 80px;
    height: 6px;
    border-radius: 3px;
    background: var(--card-track);
    overflow: hidden;
  }

  .track span {
    position: absolute;
    top: 0;
    bottom: 0;
  }

  .quiet {
    min-height: 32px;
  }

  .details {
    display: block;
    padding-bottom: 8px;
  }

  ul {
    margin: 0;
    padding: 0;
    list-style: none;
    font-variant-numeric: tabular-nums;
  }

  li {
    padding: 6px 16px 2px;
  }

  li.follows {
    padding-left: 32px;
  }

  li.last {
    padding-bottom: 8px;
    border-bottom: 1px solid var(--card-track);
  }

  li .hint {
    white-space: normal;
  }

  .about {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 14px;
  }

  .end {
    margin-left: auto;
    white-space: nowrap;
  }

  .says .end {
    font-weight: 500;
  }

  li > .track {
    display: block;
    width: auto;
    margin-top: 6px;
  }
</style>
