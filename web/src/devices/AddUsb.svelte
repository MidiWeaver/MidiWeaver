<script lang="ts">
  import Help from "../Help.svelte";
  import Icon from "../Icon.svelte";
  import type { Input, Port } from "../lib/config";
  import { DEVICE_ICONS } from "../lib/control";
  import type { Desk } from "../lib/desk.svelte";
  import { add, freeName, isFree } from "../lib/doc";
  import { HELP } from "../lib/help";
  import { nameFor } from "../lib/ports";
  import { preferences } from "../lib/prefs.svelte";
  import Icons from "./Icons.svelte";
  import NameField from "./NameField.svelte";

  const { desk, port }: { desk: Desk; port: Port | null } = $props();
  const w = $derived(preferences.words.devices);
  const { doc } = $derived(desk.draft);
  let isAbsent = $state(false);
  let device = $derived(port?.device ?? "");
  let sends = $derived(port?.sends ?? true);
  let receives = $derived(port?.receives ?? false);
  let icon = $state<(typeof DEVICE_ICONS)[number]>("usb");
  const base = $derived(port ? nameFor(port) : "device");
  let name = $derived(freeName(doc, freeName(doc, base, "inputs"), "outputs"));

  const isTaken = $derived(
    (name: string) =>
      (sends && !isFree(doc, name, "inputs")) || (receives && !isFree(doc, name, "outputs")),
  );
  const ready = $derived(device.trim() !== "" && name !== "" && (sends || receives) && !isTaken(name));

  function make() {
    const item: Input = { type: "midi", device: device.trim(), icon };
    if (icon === "usb") delete item.icon;
    desk.change((doc) => {
      if (sends) add(doc, name, "inputs", item);
      if (receives) add(doc, name, "outputs", { ...item });
    });
    desk.choose({ side: sends ? "inputs" : "outputs", name });
  }
</script>

<div>
  <div class="titled">
    <h2>{w.usbTitle}</h2>
    <Help page={HELP.midi} about={w.usbTitle} />
  </div>
  {#if !port && !isAbsent}<p>{w.usbHelp}</p>{/if}
</div>
{#if !port && !isAbsent}
  {#each desk.fresh as port, place (place)}
    <button class="port" onclick={() => desk.add({ what: "usb", port })}>
      <Icon name="usb" />
      <span>
        <b>{port.name}</b>
        {#if port.usb}<span class="small">{w.usbSocket(port.usb.path)}</span>{/if}
      </span>
    </button>
  {:else}
    <b>
      {!desk.link.engine?.runs
        ? w.engineSees
        : desk.link.ports === null
          ? w.engineSilent
          : w.nothingNew}
    </b>
  {/each}
  <div>
    <button class="quiet" onclick={() => (isAbsent = true)}>{w.prepare}</button>
  </div>
{:else}
  {#if port}
    <h3>{device}</h3>
  {:else}
    <label class="field">
      {w.portName}
      <input bind:value={device} spellcheck="false" autocomplete="off" />
    </label>
  {/if}
  <div><NameField {name} {isTaken} eager onname={(typed) => (name = typed)} /></div>
  <div>
    <label class="setting"><input type="checkbox" bind:checked={sends} />{w.sends}</label>
    <label class="setting"><input type="checkbox" bind:checked={receives} />{w.receives}</label>
  </div>
  <Icons icons={DEVICE_ICONS} chosen={icon} onicon={(name) => (icon = name)} />
  <div class="actions">
    <button class="main" disabled={!ready} onclick={make}>{w.add}</button>
    <button class="plain" onclick={() => desk.choose(null)}>{w.cancel}</button>
  </div>
{/if}

<style>
  .port {
    min-height: 56px;
    padding: 6px 14px;
    display: flex;
    align-items: center;
    gap: 12px;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--card);
    text-align: left;
  }

  .port .small {
    display: block;
  }

  .actions {
    display: flex;
    gap: 8px;
  }
</style>
