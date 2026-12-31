<script lang="ts" generics="Name extends keyof DeviceWords['icons'] & IconName">
  import Icon from "../Icon.svelte";
  import type { IconName } from "../lib/icons";
  import { preferences } from "../lib/prefs.svelte";
  import type { DeviceWords } from "../lib/words-devices";

  interface Props {
    icons: readonly Name[];
    chosen: string;
    onicon: (name: Name) => void;
  }
  const { icons, chosen, onicon }: Props = $props();
  const w = $derived(preferences.words.devices);
</script>

<div role="group" aria-label={w.icon}>
  <h3>{w.icon}</h3>
  <div class="all">
    {#each icons as name (name)}
      <button
        aria-label={w.icons[name]}
        title={w.icons[name]}
        aria-pressed={chosen === name}
        onclick={() => onicon(name)}
      >
        <Icon {name} />
      </button>
    {/each}
  </div>
</div>

<style>
  .all {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  button {
    width: 44px;
    height: 44px;
    padding: 0;
    display: grid;
    place-items: center;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--card);
  }

  button[aria-pressed="true"] {
    border: 3px solid var(--ink);
  }
</style>
