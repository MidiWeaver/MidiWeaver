<!-- The name of a node. Those that make MIDI, or read it, have the same one: a
  triangle goes before the first and after the second. -->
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
  <svg aria-hidden="true" viewBox="0 0 11 14"><path d="M1 2L9.5 7L1 12Z" /></svg>
{/snippet}

<span class={["name", side]}>{#if side === "before"}{@render triangle()}{/if}{title}{#if side === "after"}{@render triangle()}{/if}</span>

<style>
  .name {
    white-space: nowrap;
  }

  svg {
    width: 0.64em;
    height: 0.82em;
    vertical-align: -0.06em;
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
    stroke-linejoin: round;
  }

  /* Its point already leaves room when the name comes after. */
  .after svg {
    margin-left: 0.25em;
  }
</style>
