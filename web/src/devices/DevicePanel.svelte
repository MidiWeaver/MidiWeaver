<script lang="ts">
  import Help from "../Help.svelte";
  import Icon from "../Icon.svelte";
  import type { Output } from "../lib/config";
  import { DEVICE_ICONS } from "../lib/control";
  import type { Desk } from "../lib/desk.svelte";
  import { type Side, controlsOf, isFree, remove, rename, usesOf } from "../lib/doc";
  import { HELP, helpOfDevice } from "../lib/help";
  import { isIcon } from "../lib/icons";
  import { WAYS, type Way, designate, matching, shortName, stateOf, wayOf } from "../lib/ports";
  import { preferences } from "../lib/prefs.svelte";
  import Icons from "./Icons.svelte";
  import NameField from "./NameField.svelte";
  import { deletedText, usesText } from "./uses";

  interface Props {
    desk: Desk;
    side: Side;
    name: string;
    device: Output;
  }
  const { desk, side, name, device }: Props = $props();
  const w = $derived(preferences.words);
  const isDin = $derived(device.type === "midi_din");
  const icon = $derived(isIcon(device.icon) ? device.icon : isDin ? "midi" : "usb");
  const now = $derived(stateOf(desk.link.ports, device, side === "outputs"));
  const port = $derived(matching(desk.link.ports?.midi ?? [], device)[0]);

  const about = $derived.by(() => {
    if (isDin && desk.locked) return w.devices.boxSocket;
    if (isDin && now === "away") return w.devices.noSerial(device.port ?? "ttyAMA0");
    if (isDin) {
      return side === "outputs"
        ? w.devices.dinOutput
        : w.devices.dinInput(device.port ?? "ttyAMA0");
    }
    if (now === "here") return w.devices.isHere(device.device ?? "");
    if (now === "several") return w.devices.several(device.device ?? "");
    if (now === null) return "";
    return side === "outputs" ? w.devices.awayOutput : w.devices.awayInput;
  });

  /** What it can be recognised by: what is known of it now, or in the file. */
  const ways = $derived.by(() => {
    const known: Record<Way, string | null | undefined> = {
      name: device.device,
      model: device.usb_id ?? port?.usb?.id,
      unit: device.usb_serial ?? port?.usb?.serial,
      socket: device.usb_path ?? port?.usb?.path,
    };
    return WAYS.filter((way) => known[way]).map((way) => ({ way, says: known[way] }));
  });
  const way = $derived(wayOf(device));
  const others = $derived(
    desk.fresh.filter(({ sends, receives }) => (side === "outputs" ? receives : sends)),
  );

  const deleted = $derived.by(() => {
    const { config } = desk.link;
    if (!config) return "";
    const controls = side === "inputs" ? controlsOf(desk.hardware, name) : [];
    const uses = [name, ...controls].flatMap((each) =>
      usesOf(desk.draft.doc, each, side, config),
    );
    const routes = uses.filter(({ holds }) => holds).map((use) => usesText(use, w, false));
    return deletedText(controls.length, uses.length, routes, w);
  });

  function replace(event: Event & { currentTarget: HTMLSelectElement }) {
    const chosen = others[Number(event.currentTarget.value)];
    const all = desk.link.ports?.midi ?? [];
    if (!chosen) return;
    desk.edit(side, name, (item) => {
      item.device = shortName(all, chosen);
      designate(item, "name", null);
    });
  }
</script>

<div>
  <div class="titled">
    <h2><Icon name={icon} />{name}</h2>
    <Help page={isDin && desk.locked ? HELP.lock : helpOfDevice(device, side)} about={name} />
  </div>
  {#if about}<p>{about}</p>{/if}
</div>
<NameField
  {name}
  isTaken={(other) => !isFree(desk.draft.doc, other, side)}
  onname={(to) => {
    desk.change((doc, config) => rename(doc, name, to, side, config));
    desk.choose({ side, name: to });
  }}
/>
<Icons
  icons={DEVICE_ICONS}
  chosen={icon}
  onicon={(icon) => desk.edit(side, name, (item) => (item.icon = icon))}
/>
{#if !isDin}
  <div>
    <label class="field">
      {w.devices.recognise}
      <select
        value={way}
        onchange={({ currentTarget }) => {
          const way = currentTarget.value as Way;
          desk.edit(side, name, (item) => designate(item, way, port?.usb ?? null));
        }}
      >
        {#each ways as { way, says } (way)}
          <option value={way}>{w.devices.ways[way]} : {says}</option>
        {/each}
      </select>
    </label>
    <p class="small">{w.devices.wayHelp[way]}</p>
  </div>
  {#if others.length}
    <label class="field">
      {w.devices.replace}
      <select value="" onchange={replace}>
        <option value="">{w.devices.pickOther}</option>
        {#each others as other, place (place)}<option value={place}>{other.name}</option>{/each}
      </select>
    </label>
  {/if}
{/if}
{#if !(isDin && desk.locked)}
  <div>
    <button
      class="danger"
      onclick={() => {
        desk.change((doc, config) => remove(doc, name, side, config));
        desk.choose(null);
      }}>{w.devices.remove}</button
    >
    <p class="small">{deleted}</p>
  </div>
{/if}
