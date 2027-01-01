<!-- A parameter: what can be set from outside the nodes. -->
<script lang="ts">
  import NameField from "../devices/NameField.svelte";
  import Help from "../Help.svelte";
  import type { Bench } from "../lib/bench.svelte";
  import type { ParamFile } from "../lib/config";
  import { settingText } from "../lib/face";
  import {
    dropParam,
    isParamFree,
    nextOption,
    renameParam,
    setOptions,
    usesOfParam,
  } from "../lib/patch-edit";
  import { HELP } from "../lib/help";
  import { preferences } from "../lib/prefs.svelte";
  import { type Setting, settingOf } from "../lib/settings";
  import Field from "./Field.svelte";
  import NodeTitle from "./NodeTitle.svelte";
  import { nodeWords, paramText } from "./words";

  const { bench, name, param }: { bench: Bench; name: string; param: ParamFile } = $props();
  const w = $derived(preferences.words);
  const p = $derived(w.patch);
  const uses = $derived(bench.file ? usesOfParam(bench.file, name) : []);
  const isSet = $derived(bench.file?.flows?.some(({ to }) => to === `$${name}`) ?? false);
  const isLive = $derived(["unipolar", "bipolar", "on_off", "selector"].includes(param.type));
  const help = $derived.by(() => {
    if (isSet) return p.param.set;
    if (isLive) return p.param.live;
    return param.type === "duration" ? p.param.time : p.param.once;
  });
  /** What its choices are for. */
  const setting = $derived<Setting | null>(
    param.type === "selector" ? (uses[0]?.setting ?? null) : settingOf(param),
  );
  const presets = $derived(uses[0]?.node.node === "scale" ? "scales" : "chords");
  const options = $derived(param.options ?? []);
  const hasTempo = $derived(bench.tempo !== null);
  const said = (option: unknown, at: number) => param.names?.[at] ?? settingText(option, w);

  const change = (make: (param: ParamFile) => void, gesture = "") =>
    bench.edit((file) => {
      const param = file.params?.[name];
      if (param) make(param);
    }, gesture);
  const setAll = (options: unknown[], names = param.names) =>
    change((param) => setOptions(param, options, names));
</script>

<div>
  <div class="titled">
    <h2>{name}</h2>
    <Help page={HELP.param} about={name} />
  </div>
  <p>{help}</p>
</div>
<div>
  <NameField
    {name}
    isTaken={(typed) => bench.file !== null && !isParamFree(bench.file, typed)}
    onname={(to) =>
      bench.edit((_, doc) => {
        if (bench.name !== null) renameParam(doc, bench.name, name, to);
        return { what: "param", name: to };
      })}
  />
</div>
{#if param.type === "selector" && setting}
  <div class="options">
    <h3>{p.options}</h3>
    {#each options as option, at (at)}
      <div class="option">
        {#if param.names}
          <input
            class="entry"
            aria-label={p.nameOf(at)}
            value={param.names[at] ?? ""}
            onchange={({ currentTarget }) =>
              setAll(options, param.names?.with(at, currentTarget.value.trim() || `${at}`))}
          />
        {/if}
        <Field
          {setting}
          value={option}
          label={p.option(at + 1)}
          short
          {presets}
          {hasTempo}
          onvalue={(value) => setAll(options.with(at, value))}
        />
        {#if options.length > 2}
          <button
            class="quiet"
            aria-label={p.dropOption(at + 1)}
            onclick={() => setAll(options.toSpliced(at, 1), param.names?.toSpliced(at, 1))}
            >{p.takeOut}</button
          >
        {/if}
      </div>
    {/each}
    <button
      class="plain"
      onclick={() =>
        setAll(
          [...options, nextOption(setting, options)],
          param.names && [...param.names, `${options.length}`],
        )}>{p.addOption}</button
    >
    <button
      class="quiet"
      onclick={() =>
        change((param) =>
          setOptions(
            param,
            options,
            param.names ? undefined : options.map((option) => settingText(option, w)),
          ),
        )}>{param.names ? p.noNames : p.giveNames}</button
    >
  </div>
  <label class="field">
    {p.start}
    <select
      value={Number(param.default ?? 0)}
      onchange={({ currentTarget }) =>
        change((param) => (param.default = Number(currentTarget.value)))}
    >
      {#each options as option, at (at)}<option value={at}>{said(option, at)}</option>{/each}
    </select>
  </label>
{:else if setting}
  <div>
    <h3>{p.start}</h3>
    <Field
      {setting}
      value={param.default ?? (param.type === "duration" ? "100ms" : setting.min)}
      label={p.start}
      {presets}
      {hasTempo}
      onvalue={(value, goesOn) =>
        change((param) => (param.default = value), goesOn ? `param ${name}` : "")}
    />
    {#if param.default === undefined}<p class="small">{p.noStart}</p>{/if}
  </div>
{/if}
{#if uses.length}
  <section>
    <h3>{p.usedBy}</h3>
    {#each uses as { flow, line, place, node, setting } (`${line} ${place} ${setting.key} ${setting.at}`)}
      <button class="use" onclick={() => bench.pick({ what: "node", line, place })}>
        <b><NodeTitle name={node.node} title={nodeWords(node, w)[0]} /></b>
        <span class="small">{p.settings[setting.key] ?? setting.key}, {flow.name ?? p.line(line + 1)}</span>
      </button>
    {/each}
  </section>
{/if}
<div>
  <button
    class="danger"
    onclick={() =>
      bench.edit((file) => {
        dropParam(file, name);
        return null;
      })}>{p.dropParam}</button
  >
  <span class="said">{paramText(param, w)}</span>
</div>

<style>
  .options,
  section {
    display: grid;
    gap: 6px;
  }

  .options h3 {
    margin: 0;
  }

  .options > button {
    justify-self: start;
  }

  .option {
    padding-bottom: 6px;
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: center;
    gap: 6px 12px;
  }

  .option > .entry {
    grid-column: 1 / -1;
    width: 100%;
  }

  .use {
    min-height: 44px;
    padding: 8px 12px;
    border: 0;
    border-radius: 6px;
    background: var(--card);
    box-shadow: 0 1px 2px rgb(0 0 0 / 22%);
    text-align: left;
  }

  .use span {
    display: block;
  }
</style>
