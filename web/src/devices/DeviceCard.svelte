<script lang="ts">
  import Icon from "../Icon.svelte";
  import type { Output, State } from "../lib/config";
  import type { Desk } from "../lib/desk.svelte";
  import { type Side, controlsOf } from "../lib/doc";
  import { isIcon } from "../lib/icons";
  import { designate } from "../lib/ports";
  import { preferences } from "../lib/prefs.svelte";
  import LogOpen from "../log/Open.svelte";
  import ControlRow from "./ControlRow.svelte";
  import Learn from "./Learn.svelte";

  interface Props {
    desk: Desk;
    side: Side;
    name: string;
    device: Output;
    /** What became of it. `null` when nothing can tell. */
    state: State;
  }
  const { desk, side, name, device, state: now }: Props = $props();
  const w = $derived(preferences.words.devices);
  const isDin = $derived(device.type === "midi_din");
  const isBad = $derived(now === "away" || now === "several");
  const controls = $derived(side === "inputs" ? controlsOf(desk.hardware, name) : []);
  const found = $derived(desk.link.ports?.[side][name]?.ports ?? []);
  let learning = $state(false);

  const help = $derived.by(() => {
    if (now === "several") return w.several(device.device ?? "");
    if (isDin) return w.noSerial(device.port ?? "ttyAMA0");
    return side === "outputs" ? w.awayOutput : w.awayInput;
  });
</script>

<section class={["card", { chosen: desk.isChosen(side, name) }]}>
  <button
    class={["bar", { bad: isBad }]}
    aria-pressed={desk.isChosen(side, name)}
    onclick={() => desk.choose({ side, name })}
  >
    <Icon name={isIcon(device.icon) ? device.icon : isDin ? "midi" : "usb"} />
    <b>{name}</b>
    <span class="port">{isDin ? "DIN" : device.device}</span>
    {#if now}
      <span class="state">
        <Icon name={now === "here" ? "plugged" : "unplugged"} size={18} />
        <span class={{ word: now === "here" }}>{w.states[now]}</span>
      </span>
    {/if}
  </button>
  <LogOpen log={desk.log} device={`${side === "inputs" ? "input" : "output"} ${name}`} {name} />
  {#if isBad}
    <div class="help">
      {help}
      {#if now === "several"}
        <div class="ways">
          {#each found.filter(({ usb }) => usb) as port (port.name + port.usb?.path)}
            <button
              class="plain"
              onclick={() => desk.edit(side, name, (item) => designate(item, "socket", port.usb))}
            >
              {w.usbSocket(port.usb?.path ?? "")}
            </button>
          {/each}
        </div>
      {/if}
    </div>
  {/if}
  {#each controls as control (control)}
    {const input = $derived(desk.hardware.inputs?.[control])}
    {#if input}<ControlRow {desk} name={control} {input} />{/if}
  {/each}
  {#if side === "inputs"}
    {#if learning}
      <Learn {desk} device={name} onend={() => (learning = false)} />
    {:else if now !== "away"}
      <button class="quiet" onclick={() => (learning = true)}>{w.addControl}</button>
    {/if}
  {/if}
</section>

<style>
  section {
    container-type: inline-size;
  }

  .port {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .state {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 15px;
    font-weight: 500;
  }

  /* The name of the device matters more than a state without a problem. */
  @container (max-width: 380px) {
    .word {
      position: absolute;
      width: 1px;
      height: 1px;
      overflow: hidden;
      clip-path: inset(50%);
    }
  }

  .bad .state {
    color: var(--bad);
  }

  .help {
    padding: 10px 18px 12px;
    line-height: 1.35;
  }

  .ways {
    margin-top: 8px;
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .quiet {
    margin: 0 18px;
  }
</style>
