<!-- The name of a node. Those that make MIDI, or read it, have the same one: a
  triangle goes before the first and after the second, against the name. -->
<script lang="ts">
  import { sideOf } from "../lib/patch";

  interface Props {
    /** As it is written in the file. */
    name: string;
    title: string;
  }
  const { name, title }: Props = $props();
  const side = $derived(sideOf(name));
</script>

{#snippet triangle()}
  <svg aria-hidden="true" viewBox="0 0 8 10"><path d="M1 1L7 5L1 9Z" /></svg>
{/snippet}

<span class="name">{#if side === "before"}{@render triangle()}{/if}{title}{#if side === "after"}{@render triangle()}{/if}</span>

<style>
  .name {
    white-space: nowrap;
  }

  svg {
    width: 0.6em;
    height: 0.75em;
    fill: currentColor;
    stroke: currentColor;
    stroke-width: 1;
    stroke-linejoin: round;
  }
</style>
