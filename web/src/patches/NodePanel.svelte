<script lang="ts">
  import StepEditor from "../devices/StepEditor.svelte";
  import Help from "../Help.svelte";
  import type { Bench } from "../lib/bench.svelte";
  import type { Kind, NodeFile, PatchNode } from "../lib/config";
  import { helpOfNode } from "../lib/help";
  import { type NodeName, lineOf, nameOf, plugIn, readable } from "../lib/patch";
  import { dropNode, moveNode, setRhythm } from "../lib/patch-edit";
  import { preferences } from "../lib/prefs.svelte";
  import { type Setting, hasRhythm, settingsOf } from "../lib/settings";
  import CalcEditor from "./CalcEditor.svelte";
  import FilterEditor from "./FilterEditor.svelte";
  import NodeTitle from "./NodeTitle.svelte";
  import PointsEditor from "./PointsEditor.svelte";
  import SettingRow from "./SettingRow.svelte";
  import { nodeWords } from "./words";

  interface Props {
    bench: Bench;
    line: number;
    place: number;
  }
  const { bench, line, place }: Props = $props();
  const w = $derived(preferences.words);
  const p = $derived(w.patch);
  const now = $derived(bench.lines[line]);
  const flow = $derived(now?.flow);
  const node = $derived(flow?.through?.[place]);
  const name = $derived(node ? nameOf(node) : null);
  const kind = $derived(now?.kinds[place] ?? null);
  const words = $derived(node ? nodeWords(node, w) : ["", ""]);
  const settings = $derived(node ? settingsOf(node, kind) : []);
  /** Those that follow points. */
  const POINTS: (NodeName | null)[] = ["curve", "velocity"];

  const labelOf = (node: PatchNode, { key, at }: Setting) => {
    const place = at === undefined ? key : `${key} ${at}`;
    return p.ofNode[`${node.node} ${place}`] ?? p.settings[key] ?? key;
  };
  const put = (next: PatchNode | NodeFile) =>
    bench.edit((file) => {
      const through = file.flows?.[line]?.through;
      if (through) through[place] = next as PatchNode;
    });

  /** The places where it can go, without breaking what works. */
  function canMove(by: number): boolean {
    const { file } = bench;
    const through = [...(flow?.through ?? [])];
    if (!file || !flow || !now || place + by < 0 || place + by >= through.length) return false;
    through.splice(place + by, 0, ...through.splice(place, 1));
    const next = lineOf(file, { ...flow, through });
    return now.state === "broken" || next.state === now.state;
  }
  const move = (by: number) =>
    bench.edit((file) => {
      moveNode(file, line, place, by);
      return { what: "node", line, place: place + by };
    });
  /** Of the positions, where the line goes. */
  const names = $derived.by(() => {
    const plug = bench.file && flow ? plugIn(bench.file, flow.to) : undefined;
    return typeof plug === "object" ? (plug.names ?? []) : [];
  });
</script>

{#if node && flow && now}
  <div>
    <div class="titled">
      <h2><NodeTitle name={node.node} title={words[0] ?? ""} /> <code>{node.node}</code></h2>
      <Help page={helpOfNode(node.node)} about={node.node} />
    </div>
    <p>{words[1]}</p>
  </div>
  {#if now.broken === place}
    <p class="wrong" role="alert">{p.refuses}</p>
  {/if}
  {#if name === "filter"}
    <FilterEditor {node} onnode={put} />
  {:else if name === "calc"}
    <CalcEditor
      {node}
      others={bench.file ? readable(bench.file, flow) : []}
      onnode={put}
    />
  {:else if name === "zones" || name === "map"}
    <StepEditor
      passed={{
        node: node as unknown as NodeFile,
        from: { kind: (kind ?? "unipolar") as Kind, value: 0, size: now.sizes[place] ?? 2 },
        to: null,
        fits: true,
      }}
      {names}
      onnode={put}
    />
  {/if}
  {#if settings.length}
    <div class="settings">
      {#each settings as setting (`${setting.key} ${setting.at}`)}
        {#if setting.first !== undefined && node[setting.key] === undefined}
          <label class="setting">
            <input
              type="checkbox"
              checked={false}
              onchange={() => put({ ...node, [setting.key]: setting.first })}
            />
            {setting.key === "bank" ? p.sendBank : p.oneChannel}
          </label>
        {:else}
          <SettingRow {bench} {flow} {line} {place} {node} {setting} label={labelOf(node, setting)} />
          {#if setting.first !== undefined}
            <button
              class="quiet"
              onclick={() => {
                const { [setting.key]: _, ...rest } = node;
                put(rest as PatchNode);
              }}>{p.takeOut} ({p.settings[setting.key]})</button
            >
          {/if}
        {/if}
      {/each}
      {#if name === "to_program" && typeof node.bank === "object" && !Array.isArray(node.bank)}
        <p class="small">{p.settings.bank}. {w.devices.byHand}</p>
      {/if}
      {#if name === "arpeggiator"}
        <label class="setting">
          <input
            type="checkbox"
            checked={hasRhythm(node)}
            onchange={({ currentTarget }) => {
              const { checked } = currentTarget;
              bench.edit((file) => {
                const node = file.flows?.[line]?.through?.[place];
                if (node) setRhythm(file, node, checked);
              });
            }}
          />
          <span>{p.rhythm}<span class="small">{p.rhythmHelp}</span></span>
        </label>
      {/if}
    </div>
  {/if}
  {#if POINTS.includes(name)}
    <PointsEditor {bench} {flow} {line} {place} {node} {kind} onnode={put} />
  {/if}
  {#if name === null}<p>{p.unknown}</p>{/if}
  <div class="last">
    <button class="plain" disabled={!canMove(-1)} onclick={() => move(-1)}>{p.left}</button>
    <button class="plain" disabled={!canMove(1)} onclick={() => move(1)}>{p.right}</button>
    <button
      class="danger"
      onclick={() =>
        bench.edit((file) => {
          dropNode(file, line, place);
          return { what: "gap", line, place };
        })}>{p.takeOut}</button
    >
  </div>
{/if}

<style>
  .settings {
    display: grid;
    gap: 8px;
  }

  .wrong {
    color: var(--bad);
    font-weight: 500;
  }

  .last {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .danger {
    margin-left: auto;
  }
</style>
