<!-- The value of a setting, whatever has it: a node, or a parameter. -->
<script lang="ts">
  import Percent from "../devices/Percent.svelte";
  import { CHORDS, SCALES, noteName } from "../lib/face";
  import { bankPair } from "../lib/patch-edit";
  import { preferences } from "../lib/prefs.svelte";
  import {
    ABOVE,
    NOTES,
    type Setting,
    type Unit,
    UNITS,
    converted,
    isValid,
    parseTime,
  } from "../lib/settings";

  interface Props {
    setting: Setting;
    value: unknown;
    label: string;
    /** `goesOn` while a slider moves. */
    onvalue: (value: unknown, goesOn?: boolean) => void;
    /** Without one, no note value can be used. */
    hasTempo: boolean;
    /** For the lists of notes. */
    presets?: "chords" | "scales";
    /** A list of choices has no room for a slider. */
    short?: boolean;
  }
  const { setting, value, label, onvalue, hasTempo, presets = "chords", short = false }: Props =
    $props();
  const w = $derived(preferences.words);
  const p = $derived(w.patch);
  const { amount, min, max } = $derived(setting);
  const time = $derived(parseTime(value));
  const lists = $derived(presets === "chords" ? CHORDS : SCALES);
  const preset = $derived(
    Object.keys(lists).find((name) => `${lists[name]}` === `${value}`) ?? "",
  );
  const units = $derived(UNITS.filter((unit) => unit !== "note" || hasTempo || time?.unit === unit));

  type Typing = Event & { currentTarget: HTMLInputElement };
  /** Takes what is typed, or comes back to what was there. */
  function take(event: Typing, typed: unknown, shown: string) {
    if (isValid(setting, typed)) onvalue(typed);
    else event.currentTarget.value = shown;
  }
  const intervals = (text: string) =>
    text
      .replaceAll("−", "-")
      .split(/[\s,;]+/)
      .filter(Boolean)
      .map(Number);
  const setBank = (event: Typing, at: number) => {
    const pair = bankPair(value);
    const shown = `${pair[at]}`;
    pair[at] = event.currentTarget.valueAsNumber;
    take(event, pair, shown);
  };
</script>

{#if amount === "share" || amount === "number"}
  <span class="row">
    {#if !short}
      <input
        type="range"
        {min}
        {max}
        step="0.01"
        value={Number(value)}
        aria-label={label}
        oninput={({ currentTarget }) => onvalue(currentTarget.valueAsNumber, true)}
      />
    {/if}
    <Percent
      value={Number(value)}
      {label}
      onvalue={(value) => onvalue(amount === "share" || setting.limited ? Math.min(max, Math.max(min, value)) : value)}
    />
  </span>
{:else if amount === "duration"}
  <span class="row">
    {#if time?.unit === "note"}
      <select
        class="entry"
        aria-label={label}
        value={time.value}
        onchange={({ currentTarget }) => onvalue(currentTarget.value)}
      >
        {#each NOTES.includes(time.value) ? NOTES : [time.value, ...NOTES] as note (note)}
          <option>{note}</option>
        {/each}
      </select>
    {:else}
      <input
        class="entry"
        inputmode="decimal"
        value={time?.value ?? ""}
        aria-label={label}
        onchange={(event) => {
          const typed = event.currentTarget.value.trim().replace(",", ".");
          take(event, `${typed}${time?.unit ?? "ms"}`, time?.value ?? "");
        }}
      />
    {/if}
    <select
      class="entry unit"
      aria-label={p.unitOf(label)}
      value={time?.unit ?? "ms"}
      onchange={({ currentTarget }) =>
        onvalue(converted(time ?? { unit: "ms", value: "100" }, currentTarget.value as Unit))}
    >
      {#each units as unit (unit)}<option value={unit}>{p.units[unit]}</option>{/each}
    </select>
  </span>
{:else if amount === "switch"}
  <span class="segments" role="group" aria-label={label}>
    {#each [false, true] as each (each)}
      <button aria-pressed={value === each} onclick={() => onvalue(each)}>
        {each ? w.on : w.off}
      </button>
    {/each}
  </span>
{:else if amount === "word"}
  <select
    class="entry wide"
    aria-label={label}
    value={String(value)}
    onchange={({ currentTarget }) => onvalue(currentTarget.value)}
  >
    {#each setting.words ?? [] as word (word)}<option value={word}>{p.words[word]}</option>{/each}
  </select>
{:else if amount === "note"}
  <select
    class="entry wide"
    aria-label={label}
    value={Number(value)}
    onchange={({ currentTarget }) => onvalue(Number(currentTarget.value))}
  >
    {#each { length: max + 1 }, note}
      <option value={note}>{note === ABOVE ? p.highest : `${noteName(note)} (${note})`}</option>
    {/each}
  </select>
{:else if amount === "intervals"}
  <span class="row">
    <select
      class="entry grows"
      aria-label={label}
      value={preset}
      onchange={({ currentTarget }) => onvalue([...(lists[currentTarget.value] ?? [])])}
    >
      {#each Object.keys(lists) as name (name)}<option value={name}>{p[presets][name]}</option>{/each}
      <option value="" disabled>{p.other}</option>
    </select>
    <input
      class="entry grows"
      value={[value].flat().join(", ")}
      aria-label="{label}, {p.numbers}"
      onchange={(event) => {
        const list = intervals(event.currentTarget.value);
        take(event, list.length ? list : null, [value].flat().join(", "));
      }}
    />
  </span>
{:else if amount === "bank"}
  <span class="row">
    {#each [p.coarse, p.fine] as part, at (at)}
      <label class="small">
        {part}
        <input
          class="entry"
          type="number"
          min="0"
          max="127"
          value={bankPair(value)[at]}
          onchange={(event) => setBank(event, at)}
        />
      </label>
    {/each}
  </span>
{:else}
  <input
    class="entry"
    type="number"
    {min}
    {max}
    value={Number(value)}
    aria-label={label}
    onchange={(event) => take(event, event.currentTarget.valueAsNumber, `${value}`)}
  />
{/if}

<style>
  .row {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  input[type="range"] {
    flex: 1;
    min-width: 0;
    height: 44px;
    margin: 0;
    accent-color: var(--ink);
  }

  .unit {
    width: auto;
    flex: 1;
    font-weight: 500;
  }

  .wide,
  .grows {
    width: 100%;
    font-weight: 500;
  }

  .grows {
    flex: 1 1 0;
    min-width: 0;
  }

  label {
    display: grid;
    gap: 4px;
  }
</style>
