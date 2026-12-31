<!-- A calculation with numbers, other inputs or signals. -->
<script lang="ts">
  import Percent from "../devices/Percent.svelte";
  import type { PatchNode } from "../lib/config";
  import { CALCULATIONS } from "../lib/nodes";
  import { preferences } from "../lib/prefs.svelte";

  interface Props {
    node: PatchNode;
    /** The inputs and signals that it can use. */
    others: string[];
    onnode: (node: PatchNode) => void;
  }
  const { node, others, onnode }: Props = $props();
  const p = $derived(preferences.words.patch);
  const all = $derived([(node.with as number | string | (number | string)[]) ?? 0].flat());

  /** One value alone is not a list. */
  function put(all: (number | string)[]) {
    onnode({ ...node, with: all.length === 1 ? all[0] : all });
  }
  const namesFor = (value: number | string) => [
    ...(typeof value === "string" && !others.includes(value) ? [value] : []),
    ...others.filter((name) => name === value || !all.includes(name)),
  ];
  const free = $derived(others.find((name) => !all.includes(name)));
</script>

<label class="field">
  {p.calc[0]}
  <select
    value={node.node}
    onchange={({ currentTarget }) => onnode({ ...node, node: currentTarget.value })}
  >
    {#each CALCULATIONS as each (each)}<option value={each}>{p.calculations[each]}</option>{/each}
  </select>
</label>
<div class="all">
  <h3>{p.with}</h3>
  {#each all as value, at (at)}
    <div class="line">
      <select
        class="entry"
        aria-label="{p.with} {at + 1}"
        value={typeof value === "string" ? value : ""}
        onchange={({ currentTarget }) => put(all.with(at, currentTarget.value || 0.5))}
      >
        <option value="">{p.aNumber}</option>
        {#each namesFor(value) as name (name)}<option>{name}</option>{/each}
      </select>
      {#if typeof value === "number"}
        <Percent {value} label="{p.aNumber} {at + 1}" onvalue={(value) => put(all.with(at, value))} />
      {/if}
      {#if all.length > 1}
        <button
          class="quiet"
          aria-label="{p.dropOperand}, {value}"
          onclick={() => put(all.toSpliced(at, 1))}>{p.takeOut}</button
        >
      {/if}
    </div>
  {/each}
  <button class="quiet" onclick={() => put([...all, free ?? 0.5])}>{p.addOperand}</button>
</div>

<style>
  .all {
    display: grid;
    justify-items: start;
    gap: 6px;
  }

  h3 {
    margin: 0;
  }

  .line {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .line .entry {
    flex: 1;
    width: auto;
    min-width: 0;
  }
</style>
