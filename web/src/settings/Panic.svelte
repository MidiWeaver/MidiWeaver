<!-- Everything stops, from here or with a button. -->
<script lang="ts">
  import type { Desk } from "../lib/desk.svelte";
  import { preferences } from "../lib/prefs.svelte";
  import { isWiredSwitch } from "../lib/routes";
  import PickButton from "../setup/PickButton.svelte";

  const { desk }: { desk: Desk } = $props();
  const b = $derived(preferences.words.board);
  const { panic } = $derived(desk.hardware);
  const switches = $derived(
    Object.entries(desk.hardware.inputs ?? {}).flatMap(([name, input]) =>
      isWiredSwitch(input) ? [name] : [],
    ),
  );
</script>

<div class="box">
  <p>{b.panicHelp}</p>
  <div>
    <button class="plain" disabled={!desk.link.live} onclick={() => desk.link.panic()}>
      {b.panicNow}
    </button>
  </div>
  {#if desk.locked}
    <p>{panic === undefined ? b.panicNone : b.panicLocked(panic)}</p>
  {:else}
    <div>
      <h2>{b.panicButton}</h2>
      <PickButton
        {desk}
        label={b.panicButton}
        value={panic ?? null}
        options={switches}
        none={b.noButton}
        onpick={(button) =>
          desk.draft.change((doc) => {
            if (button === null) delete doc["hardware.toml"].panic;
            else doc["hardware.toml"].panic = button;
          })}
      />
      <p class="small">{b.panicWired}</p>
    </div>
  {/if}
</div>
