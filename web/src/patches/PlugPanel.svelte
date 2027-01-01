<!-- An input or an output of a patch. -->
<script lang="ts">
  import NameField from "../devices/NameField.svelte";
  import Help from "../Help.svelte";
  import type { Bench } from "../lib/bench.svelte";
  import type { Kind, PlugFile, PlugTable } from "../lib/config";
  import { HELP } from "../lib/help";
  import { plugKind, plugSize } from "../lib/patch";
  import { type PlugSide, dropPlug, isPlugFree, renamePlug, setPlug } from "../lib/patch-edit";
  import { preferences } from "../lib/prefs.svelte";

  interface Props {
    bench: Bench;
    side: PlugSide;
    name: string;
    plug: PlugFile;
  }
  const { bench, side, name, plug }: Props = $props();
  const p = $derived(preferences.words.patch);
  const table = $derived<PlugTable>(typeof plug === "string" ? { type: plug } : plug);
  const size = $derived(plugSize(plug) ?? 0);
  const isLast = $derived(
    side === "outputs" && Object.keys(bench.file?.outputs ?? {}).length < 2,
  );
  const kinds = $derived(Object.entries(p.kinds) as [Kind, [string, string]][]);

  const change = (change: Partial<PlugTable>) =>
    bench.edit((file) => setPlug(file, side, name, change));
</script>

<div class="titled">
  <h2>{side === "inputs" ? p.input : p.output}</h2>
  <Help page={HELP.plug} about={side === "inputs" ? p.input : p.output} />
</div>
<div>
  <NameField
    {name}
    isTaken={(typed) => bench.file !== null && !isPlugFree(bench.file, typed)}
    onname={(to) =>
      bench.edit((_, doc) => {
        if (bench.name !== null) renamePlug(doc, bench.name, name, to);
        return { what: "plug", side, name: to };
      })}
  />
</div>
{#if side === "inputs"}
  <label class="field">
    {p.receives}
    <select
      value={plugKind(plug)}
      onchange={({ currentTarget }) => change({ type: currentTarget.value as Kind })}
    >
      {#each kinds as [kind, [title, help]] (kind)}
        <option value={kind}>{title} ({help})</option>
      {/each}
    </select>
  </label>
{/if}
{#if plugKind(plug) === "selector"}
  <label class="field">
    {p.positions}
    <input
      type="number"
      min="2"
      max="128"
      value={size}
      onchange={({ currentTarget }) => {
        const positions = currentTarget.valueAsNumber;
        if (Number.isInteger(positions) && positions >= 2 && positions <= 128) change({ positions });
        else currentTarget.value = `${size}`;
      }}
    />
  </label>
  <div class="names">
    {#each table.names ?? [] as each, position (position)}
      <span>{position}</span>
      <input
        class="entry"
        aria-label={p.nameOf(position)}
        value={each}
        onchange={({ currentTarget }) =>
          change({ names: table.names?.with(position, currentTarget.value.trim()) })}
      />
    {/each}
  </div>
  <button
    class="quiet"
    onclick={() =>
      change({ names: table.names ? undefined : Array.from({ length: size }, (_, at) => `${at}`) })}
    >{table.names ? p.noNames : p.giveNames}</button
  >
{/if}
<label class="setting">
  <input
    type="checkbox"
    checked={table.optional === true}
    onchange={({ currentTarget }) => change({ optional: currentTarget.checked })}
  />
  {p.optional}
</label>
{#if isLast}
  <p class="small">{p.mustStay}</p>
{:else}
  <div>
    <button
      class="danger"
      onclick={() =>
        bench.edit((file) => {
          dropPlug(file, side, name);
          return null;
        })}>{side === "inputs" ? p.dropInput : p.dropOutput}</button
    >
  </div>
{/if}

<style>
  .names {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    align-items: center;
    gap: 6px 14px;
  }

  .names:empty {
    display: none;
  }

  .entry {
    width: 100%;
    font-weight: 500;
  }
</style>
