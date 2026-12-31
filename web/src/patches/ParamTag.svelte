<!-- A parameter that takes the place of a value. -->
<script lang="ts">
  import type { Bench } from "../lib/bench.svelte";

  const { bench, name }: { bench: Bench; name: string } = $props();
  const type = $derived(bench.file?.params?.[name]?.type ?? "midi");
</script>

<button style:--color="var(--{type}, var(--ink))" onclick={() => bench.pick({ what: "param", name })}>
  {name}
</button>

<style>
  button {
    min-height: 44px;
    padding: 0 14px;
    border: 2px solid var(--color);
    border-radius: 6px;
    background: var(--card);
    color: var(--color);
    font-weight: 600;
    overflow-wrap: anywhere;
  }
</style>
