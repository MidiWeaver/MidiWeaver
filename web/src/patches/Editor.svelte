<!-- One patch: what it receives, its lines, and what they give. -->
<script lang="ts">
  import Problems from "../Problems.svelte";
  import NameField from "../devices/NameField.svelte";
  import type { Bench, Picked } from "../lib/bench.svelte";
  import type { PatchFile } from "../lib/config";
  import { addOutput, isPatchFree } from "../lib/patch-edit";
  import { plugKind } from "../lib/patch";
  import { preferences } from "../lib/prefs.svelte";
  import LogPanel from "../log/Panel.svelte";
  import Lane from "./Lane.svelte";
  import Try from "./Try.svelte";
  import { paramText, plugText } from "./words";

  const { bench, file, name }: { bench: Bench; file: PatchFile; name: string } = $props();
  const w = $derived(preferences.words);
  const p = $derived(w.patch);
  const { draft, link, log } = $derived(bench.desk);
  const picked = $derived(bench.picked);
  const params = $derived(Object.entries(file.params ?? {}));
  const kinds = ["midi", "note", "unipolar", "bipolar", "on_off", "selector"] as const;

  const isPicked = (what: string, name: string, side?: string) =>
    picked !== null &&
    "name" in picked &&
    picked.what === what &&
    picked.name === name &&
    (!("side" in picked) || picked.side === side);
  const pick = (next: Picked, isNow: boolean) => bench.pick(isNow ? null : next);
</script>

{#snippet chip(name: string, about: string, kind: string, square: boolean, isNow: boolean, next: Picked)}
  <button class={["chip", { chosen: isNow }]} aria-pressed={isNow} onclick={() => pick(next, isNow)}>
    <span
      class={["mark", { square, dotted: kind === "duration" }]}
      style:--color="var(--{kind}, var(--ink))"
    ></span>
    <b>{name}</b><span class="small">{about}</span>
  </button>
{/snippet}

<div class="editor">
  <div class="name">
    {#key name}
      <NameField
        {name}
        label={w.devices.name}
        isTaken={(typed) => link.config !== null && !isPatchFree(draft.doc, typed, link.config)}
        onname={(to) => bench.rename(to)}
      />
    {/key}
  </div>
  {#if draft.errors.length && !bench.desk.unfinished}
    <Problems
      title={w.devices.cannotApply}
      help={w.devices.cannotApplyHelp}
      problems={draft.errors}
    />
  {/if}
  <div class="plugs">
    <section aria-label={p.comesIn}>
      <h2>{p.comesIn}</h2>
      <div>
        {#each Object.entries(file.inputs ?? {}) as [name, plug] (name)}
          {@render chip(name, plugText(plug, w), plugKind(plug), false, isPicked("plug", name, "inputs"), {
            what: "plug",
            side: "inputs",
            name,
          })}
        {/each}
        <button class="more" onclick={() => bench.pick({ what: "line" })}>{p.addInput}</button>
      </div>
    </section>
    <section aria-label={p.goesOut}>
      <h2>{p.goesOut}</h2>
      <div>
        {#each Object.entries(file.outputs ?? {}) as [name, plug] (name)}
          {@render chip(name, plugText(plug, w), plugKind(plug), false, isPicked("plug", name, "outputs"), {
            what: "plug",
            side: "outputs",
            name,
          })}
        {/each}
        <button
          class="more"
          onclick={() =>
            bench.edit((file) => ({
              what: "plug",
              side: "outputs",
              name: addOutput(file, bench.usedIn(name).length > 0),
            }))}>{p.addOutput}</button
        >
      </div>
    </section>
    {#if params.length}
      <section aria-label={p.canBeSet}>
        <h2>{p.canBeSet}</h2>
        <div>
          {#each params as [name, param] (name)}
            {@render chip(name, paramText(param, w), param.type, true, isPicked("param", name), {
              what: "param",
              name,
            })}
          {/each}
        </div>
      </section>
    {/if}
  </div>
  <div class="lanes">
    {#each bench.lines as now, line (line)}<Lane {bench} {now} {line} />{/each}
    <button class="dashed" onclick={() => bench.pick({ what: "line" })}>{p.addLine}</button>
  </div>
  <ul class="legend">
    {#each kinds as kind (kind)}
      <li><span class="line" style:--color="var(--{kind})"></span>{w.types[kind]}</li>
    {/each}
    <li><span class="line dotted" style:--color="var(--duration)"></span>{p.types.duration}</li>
  </ul>
</div>
<div class="try">
  {#if log.isOpen}<LogPanel {log} {tabs} />{:else}<Try {bench} {tabs} />{/if}
</div>
{#snippet tabs()}
  <div class="tabs" role="group" aria-label={p.below}>
    <button class="plain" aria-pressed={!log.isOpen} onclick={() => log.close()}>{p.try}</button>
    <button class="plain" aria-pressed={log.isOpen} onclick={() => log.isOpen || log.open()}>
      {w.log.title}
    </button>
  </div>
{/snippet}

<style>
  .editor {
    padding: 20px 28px 24px;
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 18px;
  }

  .editor > :global(section) {
    margin: 0;
  }

  .name {
    max-width: 360px;
  }

  .name :global(input) {
    font-size: 21px;
  }

  .plugs {
    display: flex;
    flex-wrap: wrap;
    gap: 14px 32px;
  }

  h2 {
    margin: 0 0 6px;
    font-size: 15px;
    font-weight: 500;
  }

  .plugs section > div {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .chip,
  .more {
    min-height: 44px;
    padding: 0 14px;
    border: 0;
    border-radius: 6px;
  }

  .chip {
    display: flex;
    align-items: center;
    gap: 8px;
    background: var(--card);
    box-shadow: 0 1px 2px rgb(0 0 0 / 22%);
  }

  .chip.chosen {
    box-shadow: 0 0 0 3px var(--ink);
  }

  .more {
    border: 1px dashed var(--ink);
    background: transparent;
  }

  .mark {
    width: 14px;
    height: 14px;
    border: 3px solid var(--color);
    border-radius: 7px;
  }

  .mark.square {
    border-radius: 2px;
  }

  .mark.dotted {
    border-style: dotted;
  }

  .lanes {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 12px;
  }

  .legend {
    margin: 0;
    padding: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 8px 24px;
    list-style: none;
    font-size: 15px;
  }

  .legend li {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .line {
    width: 28px;
    border-top: 4px solid var(--color);
  }

  .line.dotted {
    border-top-style: dotted;
  }

  .tabs {
    display: flex;
    gap: 6px;
  }

  .tabs button {
    font-weight: 600;
  }

  .tabs button[aria-pressed="true"] {
    background: var(--ink);
    color: var(--on-ink);
  }

  .try {
    position: sticky;
    bottom: 0;
    z-index: 1;
    box-shadow: 0 -1px 3px rgb(0 0 0 / 18%);
  }

  @media (max-width: 1079px) {
    /* The bar of the draft is there. */
    .try {
      position: static;
    }
  }

  @media (max-width: 600px) {
    .editor {
      padding: 14px 16px 20px;
    }
  }
</style>
