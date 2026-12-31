<script lang="ts">
  import type { Bench } from "../lib/bench.svelte";
  import type { Kind, PatchFile } from "../lib/config";
  import { patchesOf, pathOf } from "../lib/doc";
  import { addInput } from "../lib/patch-edit";
  import { preferences } from "../lib/prefs.svelte";
  import KindList from "./KindList.svelte";

  const { bench }: { bench: Bench } = $props();
  const p = $derived(preferences.words.patch);
  const { doc } = $derived(bench.desk.draft);
  const patches = $derived(patchesOf(doc).toSorted((a, b) => a.localeCompare(b)));

  function create(kind: Kind) {
    const file: PatchFile = { inputs: {}, outputs: { out: "midi" } };
    const from = addInput(file, kind, false);
    file.flows = [{ from, to: "out" }];
    bench.create(file, null, { what: "gap", line: 0, place: 0 });
  }
</script>

<div>
  <h2>{p.startHead}</h2>
  <p>{p.startHelp}</p>
</div>
<KindList onkind={create} />
{#if patches.length}
  <div class="copies">
    <h3>{p.copyHead}</h3>
    {#each patches as name (name)}
      <button
        class="plain"
        onclick={() => {
          const file = doc[pathOf(name)];
          if (file) bench.create(file, name);
        }}>{name}</button
      >
    {/each}
  </div>
{/if}

<style>
  .copies {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  h3 {
    flex: 1 0 100%;
  }
</style>
