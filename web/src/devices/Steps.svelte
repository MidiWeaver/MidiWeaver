<script lang="ts">
  import type { Input, Kind, NodeFile } from "../lib/config";
  import type { Desk } from "../lib/desk.svelte";
  import { isDevice, reads, tidy } from "../lib/doc";
  import { type Given, STEPS, chain, fresh, stepOf, takes } from "../lib/nodes";
  import { preferences } from "../lib/prefs.svelte";
  import { valueText } from "../lib/studio";
  import NodeTitle from "../patches/NodeTitle.svelte";
  import StepEditor from "./StepEditor.svelte";

  interface Props {
    desk: Desk;
    name: string;
    input: Input;
    /** What the control gives now, before the first step. */
    now: Given | null;
    /** How many positions it is read with. */
    size: number;
    /** Of the positions that come out in the end. */
    names: string[];
  }
  const { desk, name, input, now, size, names }: Props = $props();
  const w = $derived(preferences.words);
  const nodes = $derived(input.through ?? []);
  const passed = $derived(chain(nodes, now ?? { kind: reads(input), value: 0, size }));

  /** What a new step would receive. */
  const last = $derived.by((): { kind: Kind; size: number } => {
    const end = passed.at(-1);
    if (!end) return { kind: reads(input), size };
    if (end.to) return end.to;
    return { kind: end.from.kind, size: end.from.size };
  });
  const choices = $derived(
    STEPS.map((step) => ({ step, node: fresh(step, last.kind, last.size) })).filter(({ node }) =>
      takes(node).includes(last.kind),
    ),
  );
  const others = $derived(
    Object.entries(desk.hardware.inputs ?? {}).filter(
      ([other, { through, ...rest }]) =>
        other !== name && !isDevice(rest) && through?.length && reads(rest) === reads(input),
    ),
  );
  let adding = $state(false);

  function set(nodes: NodeFile[]) {
    desk.edit("inputs", name, (item) => {
      item.through = nodes;
      tidy(item);
    });
  }
  const titleOf = (node: NodeFile) => {
    const step = stepOf(node);
    return step ? w.devices.steps[step][0] : node.node;
  };
  const said = ({ kind, value }: Given, isLast: boolean) =>
    valueText(kind, kind === "on_off" ? value >= 0.5 : value, isLast ? names : [], w);
  function add(nodes: NodeFile[]) {
    adding = false;
    set(nodes);
  }
</script>

<div>
  <h3>{w.devices.transform}</h3>
  <p class="small">{w.devices.transformHelp}</p>
  <ol>
    {#each passed as each, place (place)}
      {const title = $derived(titleOf(each.node))}
      <li class={{ broken: !each.fits }}>
        <div class="head">
          <b><NodeTitle name={each.node.node} {title} /></b>
          {#if !each.fits}
            <span class="wrong">
              {w.devices.needs(w.or(takes(each.node).map((kind) => w.types[kind])))}
            </span>
          {:else if now && each.to}
            <span class="now">
              <span class="mark" style:background="var(--{each.to.kind})"></span>
              {said(each.to, place === passed.length - 1)}
            </span>
          {/if}
        </div>
        <StepEditor
          passed={each}
          names={place === passed.length - 1 ? names : []}
          onnode={(node) => set(nodes.map((old, at) => (at === place ? node : old)))}
        />
        <div class="ways">
          {#if place}
            <button
              class="quiet"
              aria-label="{w.devices.up}, {title}"
              onclick={() => {
                const all = [...nodes];
                all.splice(place - 1, 0, ...all.splice(place, 1));
                set(all);
              }}>{w.devices.up}</button
            >
          {/if}
          <button
            class="quiet"
            aria-label="{w.devices.takeOut}, {title}"
            onclick={() => set(nodes.filter((_, at) => at !== place))}>{w.devices.takeOut}</button
          >
        </div>
      </li>
    {/each}
  </ol>
  {#if adding}
    <div class="choices" role="group" aria-label={w.devices.addStep}>
      {#each choices as { step, node } (step)}
        {const [title, says] = $derived(w.devices.steps[step])}
        <button onclick={() => add([...nodes, node])}><b><NodeTitle name={step} {title} /></b><span>{says}</span></button>
      {/each}
      {#if !nodes.length}
        {#each others as [other, { through }] (other)}
          <button onclick={() => add(through ?? [])}>
            <b>{w.devices.copyFrom(other)}</b>
            <span>{(through ?? []).map(titleOf).join(", ")}</span>
          </button>
        {/each}
      {/if}
      <button class="quiet" onclick={() => (adding = false)}>{w.devices.cancel}</button>
    </div>
  {:else}
    <button class="dashed" onclick={() => (adding = true)}>{w.devices.addStep}</button>
  {/if}
</div>

<style>
  ol {
    list-style: none;
    margin: 8px 0 0;
    padding: 0;
  }

  li {
    margin-bottom: 8px;
    padding: 10px 14px 0;
    display: grid;
    gap: 8px;
    border-radius: 6px;
    background: var(--card);
  }

  li.broken {
    box-shadow: 0 0 0 2px var(--bad);
  }

  .head {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: center;
    gap: 0 12px;
  }

  .wrong {
    color: var(--bad);
    font-weight: 500;
  }

  .now {
    display: flex;
    align-items: center;
    gap: 8px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }

  .mark {
    width: 10px;
    height: 10px;
    border-radius: 5px;
  }

  .ways {
    display: flex;
    justify-content: flex-end;
    gap: 18px;
  }

  .choices {
    display: grid;
    gap: 6px;
  }

  .choices button:not(.quiet) {
    min-height: 52px;
    padding: 6px 14px;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--card);
    text-align: left;
    line-height: 1.25;
  }

  .choices b,
  .choices span {
    display: block;
  }

  .choices span {
    font-size: 15px;
    color: var(--ink-2);
  }
</style>
