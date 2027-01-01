<script lang="ts">
  import type { PatchNode } from "../lib/config";
  import { beatsOf, drawingOf, faceOf } from "../lib/face";
  import { type Point, boundIn, operands } from "../lib/patch";
  import { preferences } from "../lib/prefs.svelte";
  import NodeTitle from "./NodeTitle.svelte";
  import { nodeWords } from "./words";

  interface Props {
    node: PatchNode;
    kind: Point;
    /** What goes out of it. */
    gives: Point;
    params: Record<string, string>;
    isChosen: boolean;
    isBroken: boolean;
    onpick: () => void;
  }
  const { node, kind, gives, params, isChosen, isBroken, onpick }: Props = $props();
  const w = $derived(preferences.words);
  const [WIDTH, HEIGHT] = [96, 34];

  const [title] = $derived(nodeWords(node, w));
  const face = $derived(faceOf(node, w));
  const beats = $derived(beatsOf(node));
  const drawing = $derived(drawingOf(node, kind));
  const bound = $derived([...new Set(boundIn(node).map(({ name }) => name))]);
  const points = $derived(
    drawing?.map(([x, y]) => `${x * WIDTH},${(1 - y) * (HEIGHT - 4) + 2}`).join(" "),
  );
</script>

<button class={{ chosen: isChosen, broken: isBroken }} aria-pressed={isChosen} onclick={onpick}>
  <b><NodeTitle name={node.node} {title} /></b>
  <span class="file">{node.node}</span>
  {#if beats}
    <span class="beats" aria-hidden="true">
      {#each beats as plays, step (step)}<span class={{ plays }}></span>{/each}
    </span>
  {:else if drawing}
    <svg aria-hidden="true" viewBox="0 0 {WIDTH} {HEIGHT}" width={WIDTH} height={HEIGHT}>
      <polyline {points} stroke="var(--{gives ?? "ink"})" />
    </svg>
  {/if}
  {#if face.main && !bound.includes(face.main)}<span class="value">{face.main}</span>{/if}
  {#if face.small}<span class="small">{face.small}</span>{/if}
  {#if operands(node).length || bound.length}
    <span class="tags">
      {#each operands(node) as name (name)}<span class="tag">{name}</span>{/each}
      {#each bound as name (name)}
        <span class="tag param" style:--color="var(--{params[name]}, var(--ink))">{name}</span>
      {/each}
    </span>
  {/if}
</button>

<style>
  button {
    flex: none;
    min-width: 112px;
    max-width: 210px;
    min-height: 92px;
    padding: 9px 12px;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    border: 0;
    border-radius: 8px;
    background: var(--card);
    box-shadow: 0 1px 2px rgb(0 0 0 / 22%);
    line-height: 1.25;
    text-align: left;
  }

  .chosen {
    box-shadow: 0 0 0 3px var(--ink);
  }

  .broken {
    box-shadow: 0 0 0 3px var(--bad);
  }

  .file {
    font-size: 13px;
    color: var(--tech);
  }

  .value {
    margin-top: 6px;
    font-size: 18px;
    font-weight: 600;
  }

  .small {
    font-size: 14px;
  }

  svg {
    margin-top: 6px;
    overflow: visible;
    fill: none;
    stroke-width: 2.5;
    stroke-linejoin: round;
  }

  .beats {
    margin-top: 10px;
    display: flex;
    gap: 2px;
  }

  .beats span {
    width: min(14px, calc(170px / 16 - 2px));
    height: 14px;
    background: var(--card-track);
  }

  .beats .plays {
    background: var(--ink);
  }

  .tags {
    margin-top: 6px;
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }

  .tag {
    padding: 0 6px;
    border: 1px solid var(--line);
    border-radius: 4px;
    font-size: 14px;
    font-weight: 500;
  }

  .tag.param {
    border: 2px solid var(--color);
    color: var(--color);
  }
</style>
