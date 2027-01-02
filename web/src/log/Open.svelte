<!-- Opens the log on this device alone, from the bar that has its name. -->
<script lang="ts">
  import Icon from "../Icon.svelte";
  import type { Log } from "../lib/log.svelte";
  import { PI } from "../lib/log";
  import { preferences } from "../lib/prefs.svelte";

  interface Props {
    log: Log;
    /** As the engine names it, such as `input keyboard`. */
    device: string;
    name: string;
  }
  const { log, device, name }: Props = $props();
  const l = $derived(preferences.words.log);
  const isAlone = $derived(log.isAlone(device));
  const away = $derived(device !== PI && log.isAway(device));
</script>

<!-- The engine does not know what has just been added to the draft. -->
{#if log.devices.includes(device)}
  <button
    class={["log", { away }]}
    aria-pressed={isAlone}
    aria-label={l.of(name)}
    title={l.of(name)}
    onclick={() => (isAlone ? log.close() : log.open(device))}
  >
    <Icon name="list" size={20} />
  </button>
{/if}

<style>
  button {
    position: absolute;
    top: 1px;
    right: 2px;
    width: 44px;
    height: 44px;
    display: grid;
    place-items: center;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--on-bar);
  }

  .away {
    color: var(--ink);
  }

  button[aria-pressed="true"] {
    background: var(--on-bar);
    color: var(--bar);
  }

  .away[aria-pressed="true"] {
    background: var(--ink);
    color: var(--on-ink);
  }
</style>
