<script lang="ts">
  import type { Doc } from "../lib/doc";
  import type { Draft } from "../lib/draft.svelte";
  import { preferences } from "../lib/prefs.svelte";

  interface Props {
    draft: Draft;
    file?: keyof Doc;
    /** There are several in the page. */
    named?: boolean;
  }
  const { draft, file = "hardware.toml", named = false }: Props = $props();
  const w = $derived(preferences.words.devices);
  let open = $state(false);
  let text = $state("");

  $effect(() => {
    void draft.doc;
    if (!open) return;
    let isLast = true;
    void draft.written(file).then((written) => {
      if (isLast) text = written;
    });
    return () => (isLast = false);
  });
</script>

<div>
  <button class="quiet" aria-expanded={open} onclick={() => (open = !open)}>
    {open ? w.hideFile : named ? `${w.see} ${file}` : w.showFile}
  </button>
  {#if open}
    <p class="small">{file}</p>
    <pre>{text}</pre>
  {/if}
</div>

<style>
  pre {
    margin: 6px 0 0;
    padding: 12px 14px;
    border-radius: 6px;
    background: var(--card);
    font: 13px/1.5 ui-monospace, Menlo, Consolas, monospace;
    overflow-x: auto;
  }
</style>
