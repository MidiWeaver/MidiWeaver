<script lang="ts">
  import type { Input } from "../lib/config";
  import { addLearned, learned } from "../lib/control";
  import type { Desk } from "../lib/desk.svelte";
  import { controlsOf } from "../lib/doc";
  import { isOf } from "../lib/ports";
  import { preferences } from "../lib/prefs.svelte";

  interface Props {
    desk: Desk;
    /** The device that is listened to. */
    device: string;
    onend: () => void;
  }
  const { desk, device, onend }: Props = $props();
  const w = $derived(preferences.words.devices);
  let found = $state.raw<{ name: string; control: Input } | null>(null);
  const isDin = $derived(desk.hardware.inputs?.[device]?.type === "midi_din");

  function add(control: Input) {
    let name = "";
    desk.change((doc) => (name = addLearned(doc, control)));
    onend();
    desk.choose({ side: "inputs", name });
  }

  $effect(() =>
    desk.link.listen((heard) => {
      if (found || !desk.isFrom(heard, device)) return;
      const control = learned(device, heard);
      if (!control) return;
      const inputs = desk.hardware.inputs ?? {};
      const name = controlsOf(desk.hardware, device).find((name) => {
        const input = inputs[name];
        return input && isOf(heard, input);
      });
      if (name) found = { name, control };
      else add(control);
    }),
  );
</script>

<div class="learn" role="status">
  {#if found}
    {const { name, control } = $derived(found)}
    <b>{w.known(name)}</b>
    <div class="ways">
      <button class="plain" onclick={() => (onend(), desk.choose({ side: "inputs", name }))}>
        {w.see}
      </button>
      <button class="plain" onclick={() => add(control)}>{w.addAnyway}</button>
      <button class="plain" onclick={onend}>{w.cancel}</button>
    </div>
  {:else}
    <b>{w.move}</b>
    <p class="small">
      {desk.link.engine?.runs ? w.moveHelp : isDin ? w.needsEngine : w.engineHears}
    </p>
    <button class="plain" onclick={onend}>{w.cancel}</button>
  {/if}
</div>

<style>
  .learn {
    padding: 8px 18px 14px;
  }

  p {
    margin: 2px 0 8px;
  }

  .ways {
    margin-top: 8px;
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
</style>
