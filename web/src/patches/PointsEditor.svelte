<!-- The points of a curve, or of a velocity. -->
<script lang="ts">
  import Percent from "../devices/Percent.svelte";
  import type { Bench } from "../lib/bench.svelte";
  import type { FlowFile, NodeFile, PatchNode } from "../lib/config";
  import { percent } from "../lib/face";
  import { BENDS, bendOf, bent } from "../lib/nodes";
  import type { Point } from "../lib/patch";
  import { preferences } from "../lib/prefs.svelte";
  import { paramIn, placesOf } from "../lib/settings";
  import SettingRow from "./SettingRow.svelte";

  interface Props {
    bench: Bench;
    flow: FlowFile;
    line: number;
    place: number;
    node: PatchNode;
    kind: Point;
    onnode: (node: PatchNode) => void;
  }
  const { bench, flow, line, place, node, kind, onnode }: Props = $props();
  const w = $derived(preferences.words);
  const p = $derived(w.patch);
  const MOST = 16;
  const isCurve = $derived(node.node === "curve");
  const at = $derived((node.in as number[] | undefined) ?? [0, 1]);
  const out = $derived(node.out as unknown[]);
  const lowest = $derived(kind === "bipolar" ? -1 : 0);
  const bend = $derived(isCurve ? bendOf(node as NodeFile) : null);
  const round = (value: number) => Number(value.toFixed(3));

  function addPoint() {
    // In the middle of the widest part.
    const widths = at.slice(1).map((x, before) => x - (at[before] ?? 0));
    const before = widths.indexOf(Math.max(...widths));
    const [x0 = 0, x1 = 1] = at.slice(before, before + 2);
    const numbers = out.slice(before, before + 2).map((y) => (paramIn(y) === null ? Number(y) : 0.5));
    const y = numbers.reduce((sum, y) => sum + y, 0) / 2;
    onnode({
      ...node,
      in: at.toSpliced(before + 1, 0, round((x0 + x1) / 2)),
      out: out.toSpliced(before + 1, 0, round(y)),
    });
  }
  function dropPoint(point: number) {
    const next: PatchNode = { ...node, in: at.toSpliced(point, 1), out: out.toSpliced(point, 1) };
    // A velocity with both its ends has no need of `in`.
    if (!isCurve && at.length === 3) delete next.in;
    onnode(next);
  }
  function move(point: number, x: number) {
    const [before = 0, after = 1] = [at[point - 1], at[point + 1]];
    const free = Math.min(after - 0.001, Math.max(before + 0.001, x));
    onnode({ ...node, in: at.with(point, round(free)) });
  }
  function retype(as: string) {
    const { as: _, ...rest } = node;
    onnode((as ? { ...rest, as } : rest) as PatchNode);
  }
</script>

{#if isCurve}
  <div class="segments">
    {#each BENDS as each (each)}
      <button
        aria-pressed={bend === each}
        onclick={() => onnode({ ...bent(lowest, each), ...(node.as ? { as: node.as } : {}) } as PatchNode)}
      >
        {w.devices.bends[each]}
      </button>
    {/each}
  </div>
{/if}
{#if node.in !== undefined}
  {#each placesOf(node) as setting, point (point)}
    {const x = $derived(at[point] ?? 0)}
    <div class="point">
      {#if point > 0 && point < at.length - 1}
        <div class="line">
          <span>{w.devices.at("")}</span>
          <Percent value={x} label="{p.points} {point + 1}" onvalue={(x) => move(point, x)} />
          <button
            class="quiet"
            aria-label={p.dropPoint(percent(x, w))}
            onclick={() => dropPoint(point)}>{p.takeOut}</button
          >
        </div>
      {/if}
      <SettingRow
        {bench}
        {flow}
        {line}
        {place}
        {node}
        {setting}
        label="{w.devices.at(percent(x, w))}, {w.devices.gives}"
      />
    </div>
  {/each}
{/if}
{#if at.length < MOST}
  <button class="plain" onclick={addPoint}>{p.addPoint}</button>
{/if}
{#if isCurve}
  <label class="field">
    {p.resultType}
    <select value={node.as ?? ""} onchange={({ currentTarget }) => retype(currentTarget.value)}>
      <option value="">{p.sameType}</option>
      <option value="unipolar">{w.types.unipolar}</option>
      <option value="bipolar">{w.types.bipolar}</option>
    </select>
  </label>
{/if}

<style>
  .line {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .line .quiet {
    margin-left: auto;
  }
</style>
