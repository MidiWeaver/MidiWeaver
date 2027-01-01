<script lang="ts">
  import Help from "../Help.svelte";
  import Icon from "../Icon.svelte";
  import type { Desk } from "../lib/desk.svelte";
  import { HELP } from "../lib/help";
  import { preferences } from "../lib/prefs.svelte";
  import Pins from "./Pins.svelte";

  const { desk }: { desk: Desk } = $props();
  const w = $derived(preferences.words.devices);
</script>

{#if desk.locked}
  <div>
    <div class="titled">
      <h2><Icon name="lock" />{w.isLocked}</h2>
      <Help page={HELP.lock} about={w.isLocked} />
    </div>
    <p>{w.lockedHelp}</p>
  </div>
  <div>
    <h3>{w.still}</h3>
    <ul>
      {#each w.stillList as still (still)}<li>{still}</li>{/each}
    </ul>
  </div>
  <div>
    <button
      class="plain"
      onclick={() => desk.change((doc) => delete doc["hardware.toml"].locked)}>{w.unlock}</button
    >
    <p class="small">{w.unlockHelp}</p>
  </div>
{:else}
  <div>
    <div class="titled">
      <h2>{w.header}</h2>
      <Help page={HELP.wiring} about={w.header} />
    </div>
    <p>{w.headerHelp}</p>
  </div>
  <Pins hardware={desk.hardware} />
  <div>
    <h3>{w.isDone}</h3>
    <p>{w.lockHelp}</p>
    <button
      class="plain lock"
      onclick={() => desk.change((doc) => (doc["hardware.toml"].locked = true))}>{w.lock}</button
    >
  </div>
{/if}

<style>
  ul {
    margin: 0;
    padding: 0 0 0 20px;
    line-height: 1.6;
  }

  .lock {
    margin-top: 10px;
  }
</style>
