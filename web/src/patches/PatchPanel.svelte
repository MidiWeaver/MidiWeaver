<!-- The patch itself, while nothing in it is chosen. -->
<script lang="ts">
  import type { Bench } from "../lib/bench.svelte";
  import type { PatchFile } from "../lib/config";
  import { preferences } from "../lib/prefs.svelte";

  const { bench, file }: { bench: Bench; file: PatchFile } = $props();
  const p = $derived(preferences.words.patch);
  const used = $derived(bench.name === null ? [] : bench.usedIn(bench.name));
  let isAsking = $state(false);
</script>

<h2>{p.thisPatch}</h2>
<p>{p.hint}</p>
<div>
  {#if used.length}
    <h3>{p.usedBy}</h3>
    <ul>
      {#each used as scene, place (place)}<li>{scene ?? p.everywhere}</li>{/each}
    </ul>
  {:else}
    <p class="small">{p.unused}. {p.toLink}</p>
  {/if}
</div>
<div class="ways">
  <button class="plain" onclick={() => bench.create(file, bench.name)}>{p.copy}</button>
  <!-- Its routes go with it. -->
  <button
    class="danger"
    onclick={() => (used.length && !isAsking ? (isAsking = true) : bench.drop())}>{p.drop}</button
  >
</div>
{#if isAsking && used.length}<p role="alert">{p.dropWith(used.length)}</p>{/if}

<style>
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .ways {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
</style>
