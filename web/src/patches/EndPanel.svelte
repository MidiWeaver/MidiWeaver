<!-- Where a line goes, and its name. -->
<script lang="ts">
  import NameField from "../devices/NameField.svelte";
  import type { Bench } from "../lib/bench.svelte";
  import { type Target, canGo, linesOf, targetOf } from "../lib/patch";
  import { addSignal, dropLine, isPlugFree, renamePlug } from "../lib/patch-edit";
  import { preferences } from "../lib/prefs.svelte";

  const { bench, line }: { bench: Bench; line: number } = $props();
  const p = $derived(preferences.words.patch);
  const now = $derived(bench.lines[line]);
  const flow = $derived(now?.flow);

  const says = ({ what, name }: Target) => {
    if (what === "param") return p.toParam(name);
    return what === "signal" ? p.toSignal(name) : p.toOutput(name);
  };
  const targets = $derived.by(() => {
    const { file } = bench;
    if (!file || !flow) return [];
    const names = [
      ...Object.keys(file.outputs ?? {}),
      ...Object.keys(file.signals ?? {}),
      ...Object.keys(file.params ?? {}).map((name) => `$${name}`),
    ];
    return names
      .filter((name) => name === flow.to || canGo(file, flow, name))
      .map((to) => ({ to, target: targetOf(file, to) }))
      .filter(({ target }) => target.wants.length);
  });

  const go = (to: string | null) =>
    bench.edit((file) => {
      const flow = file.flows?.[line];
      if (!flow) return;
      if (to !== null) {
        flow.to = to;
        return;
      }
      // The signal has the type of what the line gives now.
      const kind = linesOf(file)[line]?.kinds.at(-1);
      const isKind = kind && kind !== "none" && kind !== "duration";
      flow.to = addSignal(file, isKind ? (kind === "note" ? "midi" : kind) : undefined);
    });
  const rename = (name: string) =>
    bench.edit((file) => {
      const flow = file.flows?.[line];
      if (!flow) return;
      if (name) flow.name = name;
      else delete flow.name;
    });
</script>

{#if flow && now}
  <h2>{p.end}</h2>
  <div class="targets">
    {#each targets as { to, target } (to)}
      <button aria-pressed={flow.to === to} onclick={() => go(to)}>{says(target)}</button>
    {/each}
    <button onclick={() => go(null)}>{p.newSignal}</button>
  </div>
  {#if now.target.what === null}<p class="wrong">{p.noTarget}</p>{/if}
  {#if now.target.what === "signal"}
    <div>
      {#key flow.to}
        <NameField
          name={flow.to}
          label={p.signalName}
          isTaken={(typed) => bench.file !== null && !isPlugFree(bench.file, typed)}
          onname={(to) =>
            bench.edit((_, doc) => {
              if (bench.name !== null) renamePlug(doc, bench.name, flow.to, to);
            })}
        />
      {/key}
    </div>
  {/if}
  <label class="field">
    {p.lineName}
    <input
      value={flow.name ?? ""}
      onchange={({ currentTarget }) => rename(currentTarget.value.trim())}
    />
  </label>
  <div>
    <button
      class="danger"
      onclick={() =>
        bench.edit((file) => {
          dropLine(file, line);
          return null;
        })}>{p.dropLine}</button
    >
  </div>
{/if}

<style>
  .targets {
    display: grid;
    gap: 6px;
  }

  .targets button {
    min-height: 44px;
    padding: 0 12px;
    border: 0;
    border-radius: 6px;
    background: var(--card);
    box-shadow: 0 1px 2px rgb(0 0 0 / 22%);
    font-weight: 500;
    text-align: left;
  }

  .targets button[aria-pressed="true"] {
    background: var(--ink);
    color: var(--on-ink);
  }

  .wrong {
    color: var(--bad);
    font-weight: 500;
  }
</style>
