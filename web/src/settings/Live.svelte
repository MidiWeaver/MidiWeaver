<!-- What locks the page on stage: someone here, or a switch. -->
<script lang="ts">
  import Icon from "../Icon.svelte";
  import type { Desk } from "../lib/desk.svelte";
  import { preferences } from "../lib/prefs.svelte";
  import { wiredSwitches } from "../lib/routes";
  import PickButton from "../setup/PickButton.svelte";

  const { desk }: { desk: Desk } = $props();
  const s = $derived(preferences.words.stage);
  const { live } = $derived(desk.hardware);
</script>

<div class="box">
  <p>{s.goHelp}</p>
  <div>
    <button class="plain go" disabled={!desk.link.online} onclick={() => desk.link.setStage(true)}>
      <Icon name="lock" size={20} />{s.go}
    </button>
  </div>
  {#if desk.locked}
    <p>{live === undefined ? s.boxNone : s.boxLocked(live)}</p>
  {:else}
    <div>
      <h2>{s.withSwitch}</h2>
      <PickButton
        {desk}
        label={s.withSwitch}
        value={live ?? null}
        options={wiredSwitches(desk.draft.doc)}
        none={s.noSwitch}
        onpick={(name) =>
          desk.draft.change((doc) => {
            if (name === null) delete doc["hardware.toml"].live;
            else doc["hardware.toml"].live = name;
          })}
      />
      <p class="small">{s.wired}</p>
    </div>
  {/if}
</div>

<style>
  .go {
    display: flex;
    align-items: center;
    gap: 8px;
  }
</style>
