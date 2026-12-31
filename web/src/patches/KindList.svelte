<!-- What an input can receive. -->
<script lang="ts">
  import type { Kind } from "../lib/config";
  import { preferences } from "../lib/prefs.svelte";

  const { onkind }: { onkind: (kind: Kind) => void } = $props();
  const kinds = $derived(
    Object.entries(preferences.words.patch.kinds) as [Kind, [string, string]][],
  );
</script>

<div>
  {#each kinds as [kind, [title, help]] (kind)}
    <button style:--color="var(--{kind})" onclick={() => onkind(kind)}>
      <b>{title}</b><span class="small">{help}</span>
    </button>
  {/each}
</div>

<style>
  div {
    display: grid;
    gap: 6px;
  }

  button {
    min-height: 44px;
    padding: 8px 12px;
    border: 0;
    border-left: 6px solid var(--color);
    border-radius: 6px;
    background: var(--card);
    box-shadow: 0 1px 2px rgb(0 0 0 / 22%);
    text-align: left;
  }

  span {
    display: block;
  }
</style>
