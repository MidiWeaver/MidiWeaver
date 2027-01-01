<script lang="ts">
  import type { Kind, NodeFile } from "../lib/config";
  import {
    BENDS,
    CALCULATIONS,
    MARGIN,
    THRESHOLD,
    type Calculation,
    type Passed,
    bendOf,
    bent,
    isCalculation,
    join,
    resultKind,
    retyped,
    split,
    stepOf,
  } from "../lib/nodes";
  import { preferences } from "../lib/prefs.svelte";
  import { valueText } from "../lib/studio";
  import Percent from "./Percent.svelte";

  interface Props {
    passed: Passed;
    /** Of the positions that it gives. */
    names: string[];
    onnode: (node: NodeFile) => void;
  }
  const { passed, names, onnode }: Props = $props();
  const w = $derived(preferences.words);
  const node = $derived(passed.node);
  const from = $derived(passed.from.kind);
  const step = $derived(stepOf(node));
  const kind = $derived(resultKind(node));
  const out = $derived(node.out ?? []);
  const operand = $derived([node.with ?? 0].flat());

  /** A value of one end, or of a position. */
  const said = (kind: Kind, value: number | boolean) =>
    valueText(kind, kind === "on_off" ? Boolean(value) : value, [], w);
  const lowest = $derived(from === "bipolar" ? -1 : 0);
  const kinds = ["on_off", "selector", "unipolar"] as const;

  const replaced = <T,>(all: T[], place: number, item: T) =>
    all.map((old, at) => (at === place ? item : old));
  const setOut = (place: number, item: number | boolean) =>
    onnode({ ...node, out: replaced(out, place, item) });
</script>

{#snippet results()}
  <div>
    <p class="title">{w.devices.resultIs}</p>
    <div class="segments">
      {#each kinds as each (each)}
        <button
          aria-pressed={kind === each || (kind === "bipolar" && each === "unipolar")}
          onclick={() => onnode(retyped(node, each))}>{w.devices.results[each]}</button
        >
      {/each}
    </div>
  </div>
{/snippet}

{#snippet result(place: number, label: string)}
  {const value = $derived(out[place] ?? 0)}
  <span class="gives">{w.devices.gives}</span>
  {#if kind === "on_off"}
    <select
      class="entry"
      aria-label={label}
      value={value ? "on" : "off"}
      onchange={({ currentTarget }) => setOut(place, currentTarget.value === "on")}
    >
      <option value="off">{w.off}</option>
      <option value="on">{w.on}</option>
    </select>
  {:else if kind === "selector" && names.length}
    <select
      class="entry wide"
      aria-label={label}
      value={Number(value)}
      onchange={({ currentTarget }) => setOut(place, Number(currentTarget.value))}
    >
      {#each { length: Math.max(names.length, Number(value) + 1) }, position}
        <option value={position}>{said("selector", position)}{names[position] ? ` ${names[position]}` : ""}</option>
      {/each}
    </select>
  {:else if kind === "selector"}
    <input
      class="entry"
      type="number"
      min="0"
      max="127"
      aria-label={label}
      {value}
      onchange={({ currentTarget }) => {
        const typed = currentTarget.valueAsNumber;
        if (Number.isInteger(typed)) setOut(place, typed);
        else currentTarget.value = `${value}`;
      }}
    />
  {:else}
    <Percent value={Number(value)} {label} onvalue={(value) => setOut(place, value)} />
  {/if}
{/snippet}

{#snippet share(key: "margin" | "threshold", usual: number, least: number)}
  {const label = $derived(key === "margin" ? w.devices.margin : w.devices.threshold)}
  <div class="setting">
    <span>
      {label}
      {#if key === "margin"}<span class="small">{w.devices.marginHelp}</span>{/if}
    </span>
    <Percent
      value={node[key] ?? usual}
      {label}
      onvalue={(typed) => {
        const value = Math.min(1, Math.max(least, typed));
        const { [key]: _, ...rest } = node;
        onnode(value === usual ? rest : { ...rest, [key]: value });
      }}
    />
  </div>
{/snippet}

{#snippet amount(key: "count" | "positions", label: string)}
  <label class="setting">
    {label}
    <input
      class="entry"
      type="number"
      min="2"
      max="128"
      value={node[key]}
      onchange={({ currentTarget }) => {
        const typed = currentTarget.valueAsNumber;
        if (Number.isInteger(typed) && typed >= 2 && typed <= 128) onnode({ ...node, [key]: typed });
        else currentTarget.value = `${node[key]}`;
      }}
    />
  </label>
{/snippet}

{#if step === null}
  <p class="small">{w.devices.byHand}</p>
{:else if step === "range"}
  {#each [lowest, 1] as end, place (place)}
    {const label = $derived(w.devices.at(said(from, end)))}
    <div class="line">
      <span class="from">{label}</span><span class="gives">{w.devices.gives}</span>
      <Percent value={Number(out[place])} {label} onvalue={(value) => setOut(place, value)} />
    </div>
  {/each}
{:else if step === "curve"}
  {const bend = $derived(bendOf(node))}
  {#if bend === null}<p class="small">{w.devices.byHand}</p>{/if}
  <div class="segments">
    {#each BENDS as each (each)}
      <button aria-pressed={bend === each} onclick={() => onnode(bent(lowest, each))}>
        {w.devices.bends[each]}
      </button>
    {/each}
  </div>
{:else if step === "zones"}
  {@render results()}
  {#each out, place (place)}
    {const border = $derived(place ? (node.at?.[place - 1] ?? 0) : lowest)}
    {const label = $derived(w.devices.from(said(from, border)))}
    <div class="line">
      <span class="from">
        {#if place}
          {w.devices.from("")}
          <Percent
            value={border}
            {label}
            onvalue={(value) => onnode({ ...node, at: replaced(node.at ?? [], place - 1, value) })}
          />
        {:else}{label}{/if}
      </span>
      {@render result(place, `${label}, ${w.devices.gives}`)}
    </div>
  {/each}
  <div class="ways">
    <button class="quiet" onclick={() => onnode(split(node))}>{w.devices.splitZone}</button>
    {#if out.length > 2}
      <button class="quiet" onclick={() => onnode(join(node))}>{w.devices.joinZone}</button>
    {/if}
  </div>
  {@render share("margin", 0, 0)}
{:else if step === "to_on_off"}
  {@render share("threshold", THRESHOLD, lowest)}
  {@render share("margin", MARGIN, 0)}
{:else if step === "to_selector"}
  {@render amount("positions", w.devices.positions)}
{:else if step === "steps"}
  {@render amount("count", w.devices.count)}
{:else if step === "map"}
  {@render results()}
  {#each node.in ?? [] as at, place (place)}
    {const label = $derived(typeof at === "boolean" ? (at ? w.on : w.off) : `${at}`)}
    <div class="line">
      <span class="from">{label}</span>
      {@render result(place, `${label}, ${w.devices.gives}`)}
    </div>
  {/each}
{:else if step === "calc"}
  <div class="line">
    <select
      class="entry grows"
      aria-label={w.devices.steps.calc[0]}
      value={node.node}
      onchange={({ currentTarget }) =>
        onnode({ ...node, node: currentTarget.value as Calculation })}
    >
      {#each CALCULATIONS as each (each)}
        <option value={each}>{w.devices.calculations[each]}</option>
      {/each}
    </select>
    {#each operand as value, place (place)}
      <Percent
        {value}
        label={isCalculation(node.node) ? w.devices.calculations[node.node] : ""}
        onvalue={(value) => {
          const all = replaced(operand, place, value);
          onnode({ ...node, with: Array.isArray(node.with) ? all : value });
        }}
      />
    {/each}
  </div>
{/if}

<style>
  .title {
    margin: 0 0 6px;
  }

  .line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 10px;
  }

  .from {
    flex: 1;
    min-width: 90px;
  }

  .gives {
    color: var(--ink-2);
  }

  .entry.wide {
    width: 130px;
  }

  .entry.grows {
    flex: 1;
    width: auto;
    font-weight: 500;
  }

  .ways {
    display: flex;
    flex-wrap: wrap;
    gap: 0 18px;
  }

  p {
    margin: 0;
  }
</style>
