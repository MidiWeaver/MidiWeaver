<!-- Chooses a button of the devices, in a list or by pressing it. -->
<script lang="ts">
  import type { Desk } from "../lib/desk.svelte";
  import { preferences } from "../lib/prefs.svelte";

  interface Props {
    desk: Desk;
    label: string;
    value: string | null;
    options: string[];
    onpick: (name: string | null) => void;
    /** What the list shows without a choice. */
    none: string;
    /** What a button already does. */
    note?: (name: string) => string;
  }
  const { desk, label, value, options, onpick, none, note = () => "" }: Props = $props();
  const w = $derived(preferences.words);
  let isListening = $state(false);

  $effect(() => {
    if (!isListening) return;
    return desk.link.listen((heard) => {
      const name = options.find((name) => desk.isPress(heard, name));
      if (name === undefined) return;
      isListening = false;
      onpick(name);
    });
  });
</script>

<div class="pick">
  <select
    class="entry"
    aria-label={label}
    value={value ?? ""}
    onchange={({ currentTarget }) => {
      onpick(currentTarget.value || null);
      // It stays as it is if nothing has changed.
      currentTarget.value = value ?? "";
    }}
  >
    <option value="">{none}</option>
    {#each options as name (name)}<option value={name}>{name}{note(name)}</option>{/each}
  </select>
  {#if isListening}
    <span role="status">{w.board.press}</span>
    <button class="plain" onclick={() => (isListening = false)}>{w.devices.cancel}</button>
  {:else if options.length}
    <button class="quiet" onclick={() => (isListening = true)}>{w.board.find}</button>
  {/if}
</div>

<style>
  .pick {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 12px;
  }

  select {
    width: 100%;
    max-width: 380px;
    font-weight: 500;
  }

  [role="status"] {
    font-weight: 600;
  }
</style>
