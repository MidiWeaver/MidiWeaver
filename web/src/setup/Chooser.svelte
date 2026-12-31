<!-- The patches that can go between a control and an output. -->
<script lang="ts">
  import type { Board, Choosing } from "../lib/board.svelte";
  import { preferences } from "../lib/prefs.svelte";
  import { SYSTEM, entryOf, patchesFor } from "../lib/routes";

  const { board, choosing }: { board: Board; choosing: Choosing } = $props();
  const w = $derived(preferences.words);
  const b = $derived(w.board);
  const { doc } = $derived(board.desk.draft);
  const { from, to } = $derived(choosing);
  const kind = $derived(from === null ? null : (board.config?.inputs[from] ?? null));
  const patches = $derived(board.config ? patchesFor(doc, kind, board.config) : []);
  const isSystem = (use: string) => (SYSTEM as readonly string[]).includes(use);

  /** What it does, and where the control goes in it. */
  function about(use: string): string {
    const entry = kind && board.config && !isSystem(use) && entryOf(doc, use, kind, board.config);
    const into = entry ? b.into(entry.name) : "";
    return [w.systemPatches[use]?.[1] ?? board.config?.patches[use]?.about, into]
      .filter(Boolean)
      .join(" · ");
  }
  function create() {
    const name = board.create();
    if (name) board.openPatch(name);
  }
  let box = $state<HTMLElement>();
  $effect(() => box?.scrollIntoView({ block: "nearest" }));
</script>

<section class="card chooser" bind:this={box} aria-label={b.which}>
  <h2>
    {#if from === null}{b.which}{:else}{to === null ? b.after(from) : b.between(from, to)}{/if}
  </h2>
  {#if to !== null && kind !== "midi"}<p>{b.needsMidi(to)}</p>{/if}
  {#each patches as use (use)}
    <button class="one" onclick={() => board.add(use, from, to)}>
      <b>{w.systemPatches[use]?.[0] ?? use}</b>
      {#if isSystem(use)}<span class="file">{use}</span>{/if}
      <span class="small">{about(use)}</span>
    </button>
  {/each}
  <button class="one" onclick={create}>
    <b>{b.create}</b><span class="small">{b.createHelp}</span>
  </button>
  <button class="plain" onclick={() => board.stop()}>{w.devices.cancel}</button>
</section>

<style>
  .chooser {
    padding: 14px 18px 18px;
    display: grid;
    gap: 8px;
    justify-items: start;
    outline: 2px solid var(--ink);
  }

  h2 {
    margin: 0;
    font-size: 18px;
    line-height: 1.25;
    overflow-wrap: anywhere;
  }

  p {
    margin: 0;
  }

  .one {
    width: 100%;
    min-height: 44px;
    padding: 8px 12px;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: transparent;
    text-align: left;
    line-height: 1.25;
  }

  .file {
    font-size: 14px;
    color: var(--tech);
  }

  .small {
    display: block;
  }
</style>
