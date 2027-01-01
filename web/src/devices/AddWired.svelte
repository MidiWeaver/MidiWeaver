<script lang="ts">
  import Help from "../Help.svelte";
  import Icon from "../Icon.svelte";
  import type { Input } from "../lib/config";
  import type { Desk } from "../lib/desk.svelte";
  import { type Side, add, freeName, isFree } from "../lib/doc";
  import { HELP, WIRING, address } from "../lib/help";
  import type { IconName } from "../lib/icons";
  import { preferences } from "../lib/prefs.svelte";
  import {
    adcBus,
    chipPin,
    expander,
    freeSerial,
    gpio,
    groundNear,
    isFreePin,
    place,
    places,
    users,
  } from "../lib/wiring";
  import type { Words } from "../lib/words";
  import NameField from "./NameField.svelte";
  import Pins from "./Pins.svelte";

  const { desk }: { desk: Desk } = $props();
  const w = $derived(preferences.words.devices);
  const { doc } = $derived(desk.draft);

  type Wired = keyof Words["devices"]["wired"];
  const ICONS: Record<Wired, IconName> = {
    switch: "button",
    encoder: "encoder",
    adc: "knob",
    din_in: "midi",
    din_out: "midi",
  };
  const NAMES: Record<Wired, string> = {
    switch: "button",
    encoder: "encoder",
    adc: "pot",
    din_in: "piano",
    din_out: "synth",
  };
  const kinds = Object.keys(ICONS) as Wired[];

  let what = $state<Wired | null>(null);
  let onChip = $state(false);
  /** Such as `GPIO5`, `GPA0` or `CH3`. */
  let pins = $state.raw<string[]>([]);
  let name = $state("");
  let finding = $state(false);
  let problem = $state("");

  const side: Side = $derived(what === "din_out" ? "outputs" : "inputs");
  const isDin = $derived(what === "din_in" || what === "din_out");
  const onPi = $derived((what === "switch" || what === "encoder") && !onChip);
  const need = $derived(isDin || !what ? 0 : what === "encoder" ? 2 : 1);
  const chip = $derived(expander(desk.hardware));

  const serialFor = $derived((side: Side) =>
    freeSerial(desk.hardware, side, desk.link.ports?.serial ?? []),
  );
  const serial = $derived(serialFor(side));
  let port = $derived(serial.includes("ttyAMA0") ? "ttyAMA0" : (serial[0] ?? ""));
  /** What already has the last socket. */
  const taken = $derived((kind: Wired) => {
    if (kind !== "din_in" && kind !== "din_out") return undefined;
    const side = kind === "din_in" ? "inputs" : "outputs";
    if (serialFor(side).length) return undefined;
    const all = Object.entries(desk.hardware[side] ?? {});
    return all.find(([, { type }]) => type === "midi_din")?.[0];
  });

  function choose(kind: Wired) {
    [what, onChip, pins, finding] = [kind, false, [], false];
    name = freeName(doc, NAMES[kind], kind === "din_out" ? "outputs" : "inputs");
  }
  function pick(pin: string) {
    pins = pins.includes(pin) ? pins.filter((other) => other !== pin) : [...pins, pin].slice(-need);
  }

  $effect(() => {
    if (!finding) return;
    problem = "";
    return desk.link.listen((heard) => {
      if (heard.problem) {
        problem = heard.problem;
        finding = false;
      }
      const { pin } = heard;
      if (pin === undefined || !isFreePin(pin, users(desk.hardware))) return;
      if (!pins.includes(`GPIO${pin}`)) pins = [...pins, `GPIO${pin}`];
      if (pins.length >= need) finding = false;
    }, true);
  });

  const ready = $derived(
    what !== null && pins.length === need && name !== "" && isFree(doc, name, side) &&
      (!isDin || port !== "") && (!onChip || chip !== null),
  );
  const guide = $derived(what && WIRING[what === "switch" && onChip ? "chip" : what]);

  /** What goes where: a part, a wire, and the number of its pin. */
  const wires = $derived.by((): [string, string, string][] => {
    if (!what || pins.length !== need) return [];
    const on = (pin: string): string => {
      const number = gpio(pin);
      if (number !== null) return w.pinOf(place(number), "Pi");
      return w.pinOf(chipPin(pin), pin.startsWith("CH") ? "MCP3008" : "MCP23017");
    };
    const wire = (part: string, pin = ""): [string, string, string] => [part, pin, on(pin)];
    const [first = "", second] = pins;
    const near = gpio(pins.at(-1));
    const ground = near === null ? "" : w.pinOf(groundNear(place(near)), "Pi");
    const all: [string, string, string][] = [];
    if (what === "switch") all.push(wire(w.oneLeg, first), [w.otherLeg, "GND", ground]);
    if (what === "encoder") {
      all.push(wire("A", first), [w.common, "GND", ground], wire("B", second));
    }
    if (what === "adc") {
      all.push([w.oneEnd, "3V3", ""], wire(w.middle, first), [w.otherEnd, "GND", ""]);
    }
    if (isDin && (port === "ttyAMA0" || port === "ttyS0")) {
      all.push(wire(w.socket, what === "din_in" ? "GPIO15" : "GPIO14"));
    }
    if (onChip) all.push(wire(w.interrupt, chip?.interrupt));
    return all;
  });

  function make() {
    if (!what) return;
    const [first = "", second = ""] = pins;
    const serialPort = port === "ttyAMA0" ? {} : { port };
    const item: Record<Wired, Input> = {
      switch: { type: "switch", ...(onChip ? chip : {}), pin: first },
      encoder: { type: "encoder", ...(onChip ? chip : {}), pins: [first, second], icon: "encoder" },
      adc: { type: "adc", chip: "mcp3008", bus: adcBus(desk.hardware), channel: chipPin(first) - 1 },
      din_in: { type: "midi_din", ...serialPort },
      din_out: { type: "midi_din", ...serialPort },
    };
    const kind = what;
    desk.change((doc) => add(doc, name, side, item[kind]));
    desk.choose({ side, name });
  }
</script>

<div>
  <div class="titled">
    <h2>{w.wiredTitle}</h2>
    <Help page={HELP.wiring} about={w.wiredTitle} />
  </div>
  {#if !what}<p>{w.wiredHelp}</p>{/if}
</div>
<div class="kinds">
  {#each kinds as kind (kind)}
    {const [title, says] = $derived(w.wired[kind])}
    {const user = $derived(taken(kind))}
    <button
      class="kind"
      aria-pressed={what === kind}
      disabled={user !== undefined}
      onclick={() => choose(kind)}
    >
      <Icon name={ICONS[kind]} />
      <span><b>{title}</b><span>{user === undefined ? says : w.usedBy(user)}</span></span>
    </button>
  {/each}
</div>

{#if what === "switch" || what === "encoder"}
  <div class="segments">
    <button aria-pressed={!onChip} onclick={() => ([onChip, pins] = [false, []])}>{w.onPi}</button>
    <button
      aria-pressed={onChip}
      onclick={() => ([onChip, pins, finding] = [true, [], false])}>{w.onChip}</button
    >
  </div>
{/if}
{#if onPi && pins.length < need}
  <div class="find" role="status">
    <b>{need === 2 ? w.turn : w.press}</b>
    {#if !desk.link.engine?.runs}
      <p>{w.engineFinds}</p>
    {:else if finding}
      <p>{w.finding}</p>
      <button class="plain" onclick={() => (finding = false)}>{w.cancel}</button>
    {:else}
      <button class="plain" onclick={() => (finding = true)}>
        {need === 2 ? w.findPins : w.findPin}
      </button>
    {/if}
    {#if problem}<p class="wrong">{w.cannotFind} : {problem}</p>{/if}
  </div>
{/if}
{#if onPi}
  <div>
    <h3>{need === 2 ? w.orPins : w.orPin}</h3>
    <Pins
      hardware={desk.hardware}
      chosen={pins.map((pin) => gpio(pin) ?? 0)}
      onpin={(pin) => pick(`GPIO${pin}`)}
    />
  </div>
{:else if need && onChip && !chip}
  <p class="wrong">{w.noInterrupt}</p>
{:else if need}
  <div>
    <h3>{what === "adc" ? w.whichInput : need === 2 ? w.whichPins : w.whichPin}</h3>
    <div class="places">
      {#each places(desk.hardware, what === "adc" ? "mcp3008" : "mcp23017") as { pin, user } (pin)}
        <button aria-pressed={pins.includes(pin)} disabled={user !== undefined} onclick={() => pick(pin)}>
          {pin}<span>{user ?? ""}</span>
        </button>
      {/each}
    </div>
  </div>
{/if}
{#if isDin && (serial.length > 1 || port !== "ttyAMA0")}
  <label class="field">
    {w.serialPort}
    <select bind:value={port}>
      {#each serial as name (name)}<option>{name}</option>{/each}
    </select>
  </label>
{/if}

{#if wires.length}
  <div>
    <h3>{w.toWire}</h3>
    <ul>
      {#each wires as [part, wire, where] (part)}
        <li><span>{part}</span><span class="small"><code>{wire}</code> {where}</span></li>
      {/each}
    </ul>
    <p><b>{w.switchOff}</b></p>
  </div>
{/if}
{#if guide}
  <p class="small guide">
    <a href={address(guide)} target="_blank" rel="noreferrer" title={preferences.words.helpTitle}>
      {w.guide}
    </a>
  </p>
{/if}
{#if what}
  <div>
    <NameField {name} isTaken={(name) => !isFree(doc, name, side)} eager onname={(typed) => (name = typed)} />
  </div>
{/if}
<div class="actions">
  {#if what}<button class="main" disabled={!ready} onclick={make}>{w.add}</button>{/if}
  <button class="plain" onclick={() => desk.choose(null)}>{w.cancel}</button>
</div>

<style>
  .kinds {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 6px;
  }

  .kind {
    min-height: 60px;
    padding: 6px 12px;
    display: flex;
    align-items: center;
    gap: 10px;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--card);
    text-align: left;
    line-height: 1.2;
    font-size: 14px;
  }

  .kind b {
    display: block;
    font-size: 15px;
  }

  .kind[aria-pressed="true"] {
    background: var(--tint);
  }

  .find {
    padding: 12px 14px;
    border-radius: 6px;
    background: var(--card);
  }

  .find b {
    display: block;
  }

  .find button {
    margin-top: 8px;
  }

  .places {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 6px;
  }

  .places button {
    min-height: 48px;
    padding: 2px;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--card);
    font-weight: 600;
    line-height: 1.2;
    overflow-wrap: anywhere;
  }

  .places span {
    display: block;
    font-size: 13px;
    font-weight: 400;
  }

  .places button[aria-pressed="true"] {
    background: var(--ink);
    color: var(--on-ink);
  }

  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 4px;
  }

  li {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 200px;
    align-items: baseline;
    gap: 10px;
  }

  .wrong {
    color: var(--bad);
    font-weight: 500;
  }

  .guide {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .guide a {
    color: inherit;
  }

  .actions {
    display: flex;
    gap: 8px;
  }
</style>
