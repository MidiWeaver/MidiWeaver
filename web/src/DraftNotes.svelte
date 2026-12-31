<!-- What keeps the draft from being applied. -->
<script lang="ts">
  import Problems from "./Problems.svelte";
  import type { Draft } from "./lib/draft.svelte";
  import { preferences } from "./lib/prefs.svelte";

  interface Props {
    draft: Draft;
    /** What the server refuses is already shown somewhere else. */
    quiet?: boolean;
  }
  const { draft, quiet = false }: Props = $props();
  const w = $derived(preferences.words.devices);
</script>

{#if draft.outdated}
  <section class="note" role="alert">
    <b>{w.outdated}</b>
    <p>{w.outdatedHelp}</p>
    <button class="plain" onclick={() => draft.restart()}>{w.restart}</button>
  </section>
{/if}
{#if draft.failed}
  <section class="note" role="alert"><b>{w.failed}</b><p>{draft.failed}</p></section>
{/if}
{#if draft.errors.length && !quiet}
  <Problems title={w.cannotApply} help={w.cannotApplyHelp} problems={draft.errors} />
{/if}

<style>
  .note {
    margin: 0 0 14px;
    padding: 14px 18px;
    border-radius: 8px;
    background: var(--tint);
  }

  p {
    margin: 2px 0 10px;
  }
</style>
