<!-- A line of a patch, from what it receives to where it goes. -->
<script lang="ts">
  import type { Bench, Picked } from "../lib/bench.svelte";
  import { shownText } from "../lib/face";
  import type { Line } from "../lib/patch";
  import { preferences } from "../lib/prefs.svelte";
  import NodeCard from "./NodeCard.svelte";

  const { bench, now, line }: { bench: Bench; now: Line; line: number } = $props();
  const w = $derived(preferences.words);
  const p = $derived(w.patch);
  const { flow, kinds, target } = $derived(now);
  const nodes = $derived(flow.through ?? []);
  const picked = $derived(bench.picked);
  const params = $derived(
    Object.fromEntries(
      Object.entries(bench.file?.params ?? {}).map(([name, { type }]) => [name, type]),
    ),
  );
  /** While a parameter is chosen, the others are pale. */
  const isPale = (place: number) =>
    picked?.what === "param" &&
    !JSON.stringify(nodes[place]).includes(`"$${picked.name}"`);

  const color = (place: number) => {
    const kind = kinds[place];
    return !kind || kind === "none" ? "var(--line)" : `var(--${kind})`;
  };
  const isAt = (what: "node" | "gap", place: number) =>
    picked?.what === what && picked.line === line && picked.place === place;
  const isEnd = $derived(picked?.what === "end" && picked.line === line);

  function source() {
    const { from } = flow;
    if (from === undefined) return;
    if (bench.file?.inputs?.[from]) return bench.pick({ what: "plug", side: "inputs", name: from });
    // A signal is set by another line.
    const setter = bench.lines.findIndex(({ flow }) => flow.to === from);
    if (setter >= 0) bench.pick({ what: "end", line: setter });
  }
  const toggle = (next: Picked, isNow: boolean) => bench.pick(isNow ? null : next);
</script>

{#snippet cable(place: number)}
  {const isNow = $derived(isAt("gap", place))}
  {const isOpen = $derived(now.state === "open" && place === nodes.length)}
  <span
    class={["cable", { dotted: kinds[place] === "duration", open: isOpen || kinds[place] === null }]}
    style:--color={color(place)}
  >
    <span class="shown">{shownText(bench.shown(line, place), w)}</span>
    <button
      class={["add", { chosen: isNow, wanted: isOpen }]}
      aria-label={p.addNode}
      aria-pressed={isNow}
      onclick={() => toggle({ what: "gap", line, place }, isNow)}
    >
      <span aria-hidden="true">+</span>
    </button>
  </span>
{/snippet}

<section class={now.state} aria-label={flow.name ?? p.line(line + 1)}>
  <button class="title" onclick={() => toggle({ what: "end", line }, isEnd)}>
    {#if flow.name}<b>{flow.name}</b>{:else}<span>{p.title}</span>{/if}
  </button>
  <div class="lane">
    {#if flow.from === undefined}
      <span class="alone">{p.alone}</span>
    {:else}
      <button class="pill from" style:--color={color(0)} onclick={source}>{flow.from}</button>
    {/if}
    {@render cable(0)}
    {#each nodes as node, place (place)}
      <div class={["place", { pale: isPale(place) }]}>
        <NodeCard
          {node}
          kind={kinds[place] ?? null}
          gives={kinds[place + 1] ?? null}
          {params}
          isChosen={isAt("node", place)}
          isBroken={now.broken === place}
          onpick={() => toggle({ what: "node", line, place }, isAt("node", place))}
        />
      </div>
      {@render cable(place + 1)}
    {/each}
    <button
      class={["pill to", { square: target.what === "param", chosen: isEnd }]}
      style:--color="var(--{target.wants[0] ?? "line"})"
      aria-label={target.what === "param" ? p.setsParam(target.name) : p.goesTo(target.name)}
      aria-pressed={isEnd}
      onclick={() => toggle({ what: "end", line }, isEnd)}>{target.name}</button
    >
  </div>
</section>

<style>
  section {
    padding: 4px 14px 12px;
    border-radius: 8px;
    background: color-mix(in srgb, var(--ink) 6%, var(--page));
  }

  .broken {
    box-shadow: inset 0 0 0 2px var(--bad);
  }

  .title {
    min-height: 44px;
    padding: 0;
    border: 0;
    background: transparent;
    text-align: left;
  }

  .title span {
    color: var(--tech);
  }

  .lane {
    padding: 3px;
    display: flex;
    align-items: center;
    overflow-x: auto;
  }

  .place {
    flex: none;
  }

  .pale {
    opacity: 0.4;
  }

  .pill {
    flex: none;
    min-width: 72px;
    max-width: 180px;
    min-height: 44px;
    padding: 0 16px;
    border: 0;
    background: var(--color);
    color: var(--page);
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  .from {
    border-radius: 6px 22px 22px 6px;
    text-align: left;
  }

  .to {
    border-radius: 22px 6px 6px 22px;
    text-align: right;
  }

  .square {
    border: 2px solid var(--color);
    border-radius: 6px;
    background: var(--card);
    color: var(--color);
  }

  .pill.chosen {
    box-shadow: 0 0 0 3px var(--card), 0 0 0 6px var(--ink);
  }

  .alone {
    flex: none;
    max-width: 90px;
    padding-right: 8px;
    font-size: 15px;
    line-height: 1.2;
    color: var(--ink-2);
  }

  .cable {
    position: relative;
    flex: 1 0 68px;
    min-height: 92px;
    display: grid;
    place-items: center;
  }

  .cable::before {
    content: "";
    position: absolute;
    left: 0;
    right: 0;
    top: calc(50% - 2px);
    border-top: 4px solid var(--color);
  }

  .cable.dotted::before {
    border-top-style: dotted;
  }

  .cable.open::before {
    border-top: 2px dashed var(--line);
  }

  .shown {
    position: absolute;
    bottom: calc(50% + 18px);
    left: 2px;
    right: 2px;
    font-size: 14px;
    font-weight: 600;
    line-height: 1.15;
    text-align: center;
    color: var(--ink);
  }

  .add {
    position: relative;
    width: 44px;
    height: 44px;
    padding: 0;
    display: grid;
    place-items: center;
    border: 0;
    background: transparent;
  }

  .add span {
    width: 22px;
    height: 22px;
    border: 2px solid var(--color);
    border-radius: 11px;
    background: var(--card);
    font-weight: 600;
    line-height: 17px;
  }

  .add.wanted span {
    width: 34px;
    height: 34px;
    border: 2px dashed var(--ink);
    border-radius: 17px;
    font-size: 20px;
    line-height: 28px;
  }

  .add.chosen span {
    background: var(--ink);
    color: var(--on-ink);
  }

  /* From top to bottom. */
  @media (max-width: 600px) {
    .lane {
      flex-direction: column;
      align-items: flex-start;
    }

    .place,
    .place > :global(button) {
      width: 100%;
      max-width: none;
    }

    .cable {
      flex: none;
      min-height: 56px;
      width: 44px;
      margin-left: 12px;
    }

    .cable::before {
      left: calc(50% - 2px);
      right: auto;
      top: 0;
      bottom: 0;
      border-top: 0;
      border-left: 4px solid var(--color);
    }

    .cable.dotted::before {
      border-left-style: dotted;
    }

    .cable.open::before {
      border-top: 0;
      border-left: 2px dashed var(--line);
    }

    .shown {
      left: 48px;
      right: auto;
      bottom: auto;
      width: max-content;
      max-width: 60vw;
      text-align: left;
    }
  }
</style>
