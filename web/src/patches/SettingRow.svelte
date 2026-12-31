<!-- A setting of a node: its value, or the parameter that gives it. -->
<script lang="ts">
  import type { FlowFile, PatchNode } from "../lib/config";
  import type { Bench } from "../lib/bench.svelte";
  import { type Way, bind, liveParam, paramsFor, release, waysOf } from "../lib/patch-edit";
  import { preferences } from "../lib/prefs.svelte";
  import { type Setting, paramIn, read, write } from "../lib/settings";
  import Field from "./Field.svelte";
  import ParamTag from "./ParamTag.svelte";

  interface Props {
    bench: Bench;
    flow: FlowFile;
    line: number;
    place: number;
    node: PatchNode;
    setting: Setting;
    label: string;
    short?: boolean;
  }
  const { bench, flow, line, place, node, setting, label, short = false }: Props = $props();
  const p = $derived(preferences.words.patch);
  const value = $derived(read(node, setting));
  const param = $derived(paramIn(value));
  const ways = $derived(waysOf(setting));
  const shared = $derived(bench.file ? paramsFor(bench.file, flow, setting) : []);
  let isOpen = $state(false);

  const wayWords = (way: Way) =>
    p.ways[way === "live" && liveParam(setting, value).type === "selector" ? "choice" : way];

  function edit(make: (node: PatchNode) => void, gesture?: string) {
    bench.edit((file) => {
      const node = file.flows?.[line]?.through?.[place];
      if (node) make(node);
    }, gesture);
  }
  function settable(way: Way) {
    const isUsed = bench.name !== null && bench.usedIn(bench.name).length > 0;
    bench.edit((file) => {
      const node = file.flows?.[line]?.through?.[place];
      if (!node) return;
      return { what: "param", name: bind(file, node, setting, way, isUsed) };
    });
  }
</script>

<div class="setting-row">
  <div class="head">
    <span>{label}</span>
    {#if param !== null}
      <button
        class="quiet"
        aria-label={p.fixedOf(label)}
        onclick={() =>
          bench.edit((file) => {
            const node = file.flows?.[line]?.through?.[place];
            if (node) release(file, node, setting);
          })}>{p.fixed}</button
      >
    {:else if ways.length}
      <button
        class="quiet"
        aria-expanded={isOpen}
        aria-label="{p.settable}, {label}"
        onclick={() => (isOpen = !isOpen)}>{p.settable}</button
      >
    {/if}
  </div>
  {#if param !== null}
    <ParamTag {bench} name={param} />
  {:else}
    <Field
      {setting}
      {value}
      {label}
      {short}
      hasTempo={bench.tempo !== null}
      presets={node.node === "scale" ? "scales" : "chords"}
      onvalue={(value, goesOn) =>
        edit(
          (node) => write(node, setting, value),
          goesOn ? `${line} ${place} ${setting.key} ${setting.at}` : "",
        )}
    />
    {#if isOpen}
      <div class="ways" role="group" aria-label="{p.whoSets} {label}">
        <b>{p.whoSets}</b>
        {#each shared as name (name)}
          <button class="way" onclick={() => edit((node) => write(node, setting, `$${name}`))}>
            <b>{p.sameAs(name)}</b>
          </button>
        {/each}
        {#each ways as way (way)}
          {const [title, help] = $derived(wayWords(way))}
          <button class="way" onclick={() => settable(way)}>
            <b>{title}</b><span class="small">{help}</span>
          </button>
        {/each}
      </div>
    {/if}
  {/if}
</div>

<style>
  .head {
    min-height: 44px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    font-weight: 500;
  }

  .head .quiet {
    flex: none;
    font-size: 15px;
    font-weight: 400;
    color: var(--ink-2);
  }

  .ways {
    margin-top: 8px;
    display: grid;
    gap: 6px;
  }

  .way {
    min-height: 44px;
    padding: 8px 12px;
    border: 0;
    border-radius: 6px;
    background: var(--card);
    box-shadow: 0 1px 2px rgb(0 0 0 / 22%);
    text-align: left;
  }

  .way span {
    display: block;
  }
</style>
