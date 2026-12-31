<script lang="ts">
  import type { Desk } from "./lib/desk.svelte";
  import { preferences } from "./lib/prefs.svelte";

  const { desk }: { desk: Desk } = $props();
  const w = $derived(preferences.words.devices);
  const { draft } = $derived(desk);

  const wrong = $derived.by(() => {
    if (!draft.changed.length) return "";
    if (draft.outdated) return w.outdated;
    if (draft.failed) return w.failed;
    if (desk.brokenLinks) return w.brokenLinks(desk.brokenLinks);
    if (desk.brokenStep) return w.brokenStep;
    if (desk.unfinished) return preferences.words.patch.toFinish(desk.unfinished);
    if (desk.holes) return preferences.words.board.toFinish(desk.holes);
    return draft.errors.length ? w.wrongs(draft.errors.length) : "";
  });
  const says = $derived.by(() => {
    if (wrong) return wrong;
    if (draft.applying) return w.applying;
    return draft.checked ? w.draft : w.checking;
  });
</script>

{#if draft.changed.length}
  <span class={["says", { wrong }]} role="status">{says}</span>
{/if}
<button disabled={!draft.past.length || draft.applying} onclick={() => draft.undo()}>
  {w.undo}
</button>
<button class="apply" disabled={!draft.ready} onclick={() => draft.apply()}>{w.apply}</button>

<style>
  .says {
    font-weight: 500;
  }

  .wrong {
    color: var(--bar-bad);
  }

  button {
    min-height: 44px;
    padding: 0 16px;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: transparent;
  }

  .apply {
    border-color: var(--on-bar);
    background: var(--on-bar);
    color: var(--bar);
    font-weight: 600;
  }
</style>
