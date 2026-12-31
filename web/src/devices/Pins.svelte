<script lang="ts">
  import type { Hardware } from "../lib/config";
  import { preferences } from "../lib/prefs.svelte";
  import { HEADER, RESERVED, groundNear, isFreePin, place, users } from "../lib/wiring";

  interface Props {
    hardware: Hardware;
    /** The GPIOs that are being chosen. */
    chosen?: number[];
    /** Without it, the pins are only shown. */
    onpin?: (pin: number) => void;
  }
  const { hardware, chosen = [], onpin }: Props = $props();
  const w = $derived(preferences.words.devices);
  const used = $derived(users(hardware));
  const last = $derived(chosen.at(-1));
  const ground = $derived(last === undefined ? 0 : groundNear(place(last)));

  const pins = $derived(
    HEADER.map((name, at) => {
      const number = at + 1;
      if (typeof name !== "number") {
        const text = name === "GND" ? w.ground : name;
        return { number, name, text, gpio: null, near: number === ground, user: undefined };
      }
      const user = used.get(name);
      const text = RESERVED.includes(name) ? w.reserved : (user ?? `GPIO${name}`);
      return { number, name: `GPIO${name}`, text, gpio: name, near: false, user };
    }),
  );
  const canBe = (pin: number | null) => onpin !== undefined && pin !== null && isFreePin(pin, used);
</script>

<div class="header">
  {#each pins as pin (pin.number)}
    {const isChosen = $derived(pin.gpio !== null && chosen.includes(pin.gpio))}
    {const isFree = $derived(canBe(pin.gpio))}
    <svelte:element
      this={isFree ? "button" : "span"}
      role={isFree ? "button" : undefined}
      class={[
        "pin",
        { left: pin.number % 2, free: isFree, chosen: isChosen, near: pin.near, user: pin.user },
      ]}
      aria-pressed={isFree ? isChosen : undefined}
      onclick={isFree && pin.gpio !== null ? () => onpin?.(pin.gpio) : undefined}
    >
      <span class={["dot", { gpio: pin.gpio !== null }]}>{pin.number}</span>
      <span class="text">{pin.text}</span>
    </svelte:element>
  {/each}
</div>

<style>
  .header {
    padding: 8px 4px;
    display: grid;
    grid-template-columns: 1fr 1fr;
    column-gap: 4px;
    border-radius: 8px;
    background: var(--card);
    box-shadow: 0 1px 2px rgb(0 0 0 / 22%);
  }

  .pin {
    min-width: 0;
    height: 28px;
    padding: 0;
    display: flex;
    align-items: center;
    gap: 2px;
    border: 0;
    background: transparent;
    color: var(--tech);
    font-size: 14px;
  }

  .left {
    flex-direction: row-reverse;
  }

  .dot {
    flex: none;
    width: 24px;
    height: 24px;
    border: 2px solid transparent;
    border-radius: 12px;
    background: var(--tech);
    color: var(--card);
    font-size: 12px;
    font-weight: 600;
    line-height: 20px;
    text-align: center;
  }

  .gpio {
    background: var(--card-track);
    color: var(--ink);
  }

  .text {
    padding: 0 8px;
    border-radius: 4px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .free,
  .user {
    color: var(--ink);
  }

  .user,
  .near {
    font-weight: 600;
  }

  .free .dot {
    border-color: var(--ink);
    background: var(--card);
  }

  .near .text {
    background: var(--tint);
    color: var(--ink);
  }

  .chosen {
    font-weight: 600;
  }

  .chosen .text,
  .chosen .dot {
    background: var(--ink);
    color: var(--on-ink);
  }
</style>
