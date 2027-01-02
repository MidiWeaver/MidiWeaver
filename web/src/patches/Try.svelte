<!-- Plays the patch alone. -->
<script lang="ts">
  import type { Snippet } from "svelte";
  import Icon from "../Icon.svelte";
  import type { Bench } from "../lib/bench.svelte";
  import { messagesText, noteName, settingText } from "../lib/face";
  import type { Kind } from "../lib/config";
  import { preferences } from "../lib/prefs.svelte";
  import { HEARINGS } from "../lib/ears.svelte";
  import { valueText } from "../lib/studio";
  import { SOUNDS } from "../lib/synth";

  /** `tabs` say its name. */
  const { bench, tabs }: { bench: Bench; tabs: Snippet } = $props();
  const w = $derived(preferences.words);
  const p = $derived(w.patch);
  /** The white keys, from C3 to C4. */
  const KEYS = [60, 62, 64, 65, 67, 69, 71, 72];
  const { ears } = $derived(bench);
  const trial = $derived(bench.desk.link.trial);
  /** Without the one of the lines that are not finished. */
  const outputs = $derived(
    Object.entries(trial?.outputs ?? {}).filter(([name]) => bench.file?.outputs?.[name]),
  );

  function text(name: string, value: number): string {
    const { kind } = bench.ends(name);
    if (kind === "on_off") return value ? w.on : w.off;
    const param = bench.file?.params?.[name.slice(1)];
    if (name.startsWith("$") && param?.options) {
      return param.names?.[value] ?? settingText(param.options[value], w);
    }
    const plug = bench.file?.inputs?.[name];
    const names = typeof plug === "object" ? (plug.names ?? []) : [];
    return valueText(kind as Kind, value, names, w);
  }
</script>

<section aria-label={p.try}>
  <div class="what">
    {@render tabs()}
    <span class="small">{p.tryHelp}</span>
  </div>
  {#if bench.played === null}
    <p>{p.notYet}</p>
  {:else}
    {#if bench.keyed.length}
      <div class="keys">
        {#if bench.keyed.length > 1}
          <select
            class="entry"
            aria-label={p.playOn}
            value={bench.into}
            onchange={({ currentTarget }) => bench.playInto(currentTarget.value)}
          >
            {#each bench.keyed as name (name)}<option>{name}</option>{/each}
          </select>
        {/if}
        <div role="group" aria-label={p.playOn}>
          {#each KEYS as note (note)}
            <button
              aria-label={p.play(noteName(note))}
              aria-pressed={bench.keys.includes(note)}
              onclick={() => bench.press(note)}>{noteName(note)}</button
            >
          {/each}
        </div>
      </div>
    {/if}
    {#each bench.knobs as name (name)}
      {const { kind, min, max, step } = $derived(bench.ends(name))}
      {const value = $derived(Math.min(bench.at(name), max))}
      {const label = $derived(name.replace("$", ""))}
      <label class="knob" style:--color="var(--{kind})">
        <span><b>{label}</b><span>{text(name, value)}</span></span>
        <input
          type="range"
          {min}
          {max}
          {step}
          {value}
          aria-valuetext={text(name, value)}
          oninput={({ currentTarget }) => bench.turn(name, currentTarget.valueAsNumber)}
        />
      </label>
    {/each}
    <div class="gives">
      {#if trial?.errors}
        <p class="wrong">{trial.errors.join(" ")}</p>
      {:else}
        {#each outputs as [name, messages] (name)}
          <span>
            {outputs.length > 1 ? p.givesOn(name) : p.gives}
            {#each messagesText(messages, w) as message, place (place)}
              <code>{message}</code>
            {:else}
              {p.silence}
            {/each}
          </span>
        {/each}
      {/if}
    </div>
    {#if ears.isPossible}
      <div class="listen" role="group" aria-label={p.listen}>
        <button
          class="plain"
          aria-pressed={ears.isOn}
          onclick={() => (ears.isOn ? ears.stop() : ears.start())}
        >
          <Icon name="sound" /><span>{p.listen}</span>
        </button>
        {#if ears.isOn}
          <div class="segments">
            {#each HEARINGS as hearing (hearing)}
              <button
                aria-pressed={ears.hearing === hearing}
                onclick={() => (ears.hearing = hearing)}>{p.hearings[hearing]}</button
              >
            {/each}
          </div>
          <label class="sound">
            <span>{p.instrument}</span>
            <select class="entry" bind:value={ears.sound}>
              {#each SOUNDS as sound (sound)}<option value={sound}>{p.sounds[sound]}</option>{/each}
            </select>
          </label>
          <label class="volume">
            <span>{p.volume}</span>
            <input type="range" min="0" max="1" step="0.01" bind:value={ears.volume} />
          </label>
          {#if !bench.keyed.length}
            <label class="hold"
              ><input type="checkbox" bind:checked={bench.hold} /><span>{p.hold}</span></label
            >
          {/if}
          {#if ears.hearing === "both"}<span class="small">{p.bothHelp}</span>{/if}
        {/if}
      </div>
    {/if}
  {/if}
</section>

<style>
  section {
    padding: 12px 28px;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px 28px;
    background: var(--card);
  }

  .what span {
    display: block;
  }

  p {
    margin: 0;
  }

  .keys,
  .keys > div {
    display: flex;
    gap: 2px;
  }

  .keys {
    align-items: center;
    gap: 10px;
  }

  .keys select {
    width: auto;
  }

  .keys button {
    width: 44px;
    height: 60px;
    padding: 0 0 6px;
    display: grid;
    place-items: end center;
    border: 1px solid var(--line);
    border-radius: 0 0 5px 5px;
    background: var(--card);
    font-size: 13px;
  }

  .keys button[aria-pressed="true"] {
    background: var(--ink);
    color: var(--on-ink);
  }

  .knob {
    width: 180px;
  }

  .knob > span {
    display: flex;
    justify-content: space-between;
    gap: 10px;
  }

  .knob input {
    width: 100%;
    height: 32px;
    margin: 0;
    accent-color: var(--color);
  }

  .gives {
    flex: 1 1 220px;
    min-height: 26px;
    display: flex;
    flex-wrap: wrap;
    gap: 4px 20px;
  }

  .gives > span {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 6px;
    font-weight: 500;
  }

  .listen {
    flex: 1 0 100%;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 16px;
  }

  .listen > button {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .listen > button[aria-pressed="true"] {
    background: var(--ink);
    color: var(--on-ink);
  }

  .segments button {
    flex: none;
    padding: 0 14px;
  }

  .sound,
  .volume,
  .hold {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 44px;
  }

  .sound select {
    width: auto;
  }

  .volume input {
    width: 90px;
    accent-color: var(--ink);
  }

  .wrong {
    color: var(--bad);
  }

  @media (max-width: 600px) {
    section {
      padding: 12px 16px;
    }

    .keys,
    .keys > div,
    .knob {
      width: 100%;
    }

    .keys {
      flex-wrap: wrap;
    }

    .listen .segments,
    .sound,
    .sound select,
    .volume,
    .volume input {
      flex: 1 1 100%;
    }

    .volume {
      flex-wrap: nowrap;
    }

    .listen .segments button {
      flex: 1 1 auto;
      padding: 0 8px;
    }

    .keys button {
      flex: 1;
      width: auto;
    }
  }
</style>
