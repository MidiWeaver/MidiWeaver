<!-- A new line: where it starts. -->
<script lang="ts">
  import Help from "../Help.svelte";
  import type { Bench, Picked } from "../lib/bench.svelte";
  import type { Kind, PatchFile, PatchNode } from "../lib/config";
  import { HELP } from "../lib/help";
  import { freshNode } from "../lib/patch";
  import { addInput, addLine } from "../lib/patch-edit";
  import { preferences } from "../lib/prefs.svelte";
  import KindList from "./KindList.svelte";
  import { plugText } from "./words";

  const { bench }: { bench: Bench } = $props();
  const w = $derived(preferences.words);
  const p = $derived(w.patch);
  const sources = $derived(Object.entries({ ...bench.file?.inputs, ...bench.file?.signals }));

  function begin(file: PatchFile, from?: string): Picked {
    const [to = "out"] = Object.keys(file.outputs ?? {});
    const through: PatchNode[] =
      from === undefined ? [freshNode("lfo", "none", null, [], bench.tempo !== null)] : [];
    const flow = { ...(from === undefined ? {} : { from }), through, to };
    const line = addLine(file, flow);
    return { what: "gap", line, place: through.length };
  }
  const beginWith = (kind: Kind) =>
    bench.edit((file) => {
      const isUsed = bench.name !== null && bench.usedIn(bench.name).length > 0;
      return begin(file, addInput(file, kind, isUsed));
    });
</script>

<div>
  <div class="titled">
    <h2>{p.newLine}</h2>
    <Help page={HELP.line} about={p.newLine} />
  </div>
  <p>{p.comesFrom}</p>
</div>
<div class="sources">
  {#each sources as [name, plug] (name)}
    <button onclick={() => bench.edit((file) => begin(file, name))}>
      <b>{name}</b><span class="small">{plugText(plug, w)}</span>
    </button>
  {/each}
  <button onclick={() => bench.edit((file) => begin(file))}>
    <b>{p.itself[0]}</b><span class="small">{p.itself[1]}</span>
  </button>
</div>
<div>
  <h3>{p.newInput}</h3>
  <KindList onkind={beginWith} />
</div>

<style>
  .sources {
    display: grid;
    gap: 6px;
  }

  .sources button {
    min-height: 44px;
    padding: 8px 12px;
    border: 0;
    border-radius: 6px;
    background: var(--card);
    box-shadow: 0 1px 2px rgb(0 0 0 / 22%);
    text-align: left;
  }

  .sources span {
    display: block;
  }
</style>
