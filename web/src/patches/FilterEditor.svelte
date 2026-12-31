<!-- What a filter keeps, or drops. -->
<script lang="ts">
  import type { PatchNode } from "../lib/config";
  import { preferences } from "../lib/prefs.svelte";
  import { paramIn } from "../lib/settings";

  interface Props {
    node: PatchNode;
    onnode: (node: PatchNode) => void;
  }
  const { node, onnode }: Props = $props();
  const w = $derived(preferences.words);
  const p = $derived(w.patch);
  const TYPES = ["note", "cc", "pitchbend", "program", "aftertouch", "clock", "sysex"] as const;

  type Criterion = { keep: string; drop: string; label: string; min: number; max: number };
  const types = { keep: "type", drop: "except_type" };
  const numbers = $derived<Criterion[]>([
    { keep: "channels", drop: "except_channels", label: p.channels, min: 1, max: 16 },
    { keep: "cc", drop: "except_cc", label: p.ccs, min: 0, max: 127 },
  ]);
  const listOf = (key: string): unknown[] =>
    node[key] === undefined ? [] : [node[key]].flat();
  const modeOf = ({ keep, drop }: { keep: string; drop: string }) =>
    node[keep] !== undefined ? "only" : node[drop] !== undefined ? "but" : "all";
  const chosen = $derived(modeOf(types) === "but" ? listOf(types.drop) : listOf(types.keep));
  // `cc` alone needs the CC to pass.
  const hasCc = $derived(
    modeOf(types) === "all" ||
      (modeOf(types) === "only" ? chosen.includes("cc") : !chosen.includes("cc")),
  );

  function put(next: PatchNode) {
    // It needs one criterion.
    if (Object.keys(next).length < 2) next.type = "note";
    const kept = [next.type ?? []].flat();
    if (next.type !== undefined && !kept.includes("cc")) {
      delete next.cc;
      delete next.except_cc;
    }
    if ([next.except_type ?? []].flat().includes("cc")) {
      delete next.cc;
      delete next.except_cc;
    }
    onnode(next);
  }
  function set({ keep, drop }: { keep: string; drop: string }, mode: string, list: unknown[]) {
    const { [keep]: _, [drop]: __, ...rest } = node;
    const key = mode === "only" ? keep : drop;
    const next = { ...rest } as PatchNode;
    if (mode !== "all") next[key] = keep === "type" && list.length === 1 ? list[0] : list;
    put(next);
  }
  function choose(type: string) {
    const mode = modeOf(types);
    const next = chosen.includes(type) ? chosen.filter((each) => each !== type) : [...chosen, type];
    set(types, next.length ? (mode === "all" ? "only" : mode) : "all", next);
  }
</script>

{#snippet modes(mode: string, label: string, pick: (mode: string) => void)}
  <div class="segments" role="group" aria-label={label}>
    {#each [["all", p.all], ["only", p.only], ["but", p.but]] as [each = "", text] (each)}
      <button aria-pressed={mode === each} onclick={() => mode !== each && pick(each)}>{text}</button>
    {/each}
  </div>
{/snippet}

<div class="part">
  <h3>{p.messages}</h3>
  {@render modes(modeOf(types), p.messages, (mode) =>
    set(types, mode, chosen.length ? chosen : ["note"]),
  )}
  {#if modeOf(types) !== "all"}
    <div class="types">
      {#each TYPES as type (type)}
        <button aria-pressed={chosen.includes(type)} onclick={() => choose(type)}>
          {w.messages[type]}
        </button>
      {/each}
    </div>
  {/if}
</div>
{#each numbers as criterion (criterion.keep)}
  {const mode = $derived(modeOf(criterion))}
  {const list = $derived(listOf(mode === "but" ? criterion.drop : criterion.keep))}
  {#if criterion.keep !== "cc" || hasCc}
    <div class="part">
      <h3>{criterion.label}</h3>
      {@render modes(mode, criterion.label, (mode) =>
        set(criterion, mode, list.length ? list : [criterion.min || 1]),
      )}
      {#if mode !== "all"}
        <input
          class="entry"
          aria-label="{criterion.label}, {p.numbers}"
          value={list.join(", ")}
          onchange={(event) => {
            const words = event.currentTarget.value.split(/[\s,;]+/).filter(Boolean);
            const typed = words.map((word) => (list.includes(word) ? word : Number(word)));
            const isRight = typed.every(
              (each) =>
                paramIn(each) !== null ||
                (Number.isInteger(each) &&
                  Number(each) >= criterion.min &&
                  Number(each) <= criterion.max),
            );
            if (isRight && typed.length) set(criterion, mode, [...new Set(typed)]);
            else event.currentTarget.value = list.join(", ");
          }}
        />
        <p class="small">{p.numbers}</p>
      {/if}
    </div>
  {/if}
{/each}

<style>
  .part {
    display: grid;
    gap: 8px;
  }

  .types {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .types button {
    min-height: 44px;
    padding: 0 12px;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--card);
  }

  .types button[aria-pressed="true"] {
    border-color: var(--ink);
    background: var(--ink);
    color: var(--on-ink);
  }

  .entry {
    width: 100%;
  }
</style>
