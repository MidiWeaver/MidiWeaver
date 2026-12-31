<!-- The tempo: what gives it, and what follows it. -->
<script lang="ts">
  import Icon from "../Icon.svelte";
  import { hashOf } from "../lib/bench.svelte";
  import {
    MODES,
    type Mode,
    bpmOf,
    countingPatches,
    followers,
    modeOf,
    restingTempo,
    setFollowers,
    setMode,
    tapped,
    tempoText,
  } from "../lib/clock";
  import type { Setup, Tempo } from "../lib/config";
  import type { Desk } from "../lib/desk.svelte";
  import { isDevice } from "../lib/doc";
  import { preferences } from "../lib/prefs.svelte";
  import { buttonsOf, controlsGiving } from "../lib/routes";
  import { icon } from "../lib/studio";
  import PickButton from "../setup/PickButton.svelte";
  import Bpm from "./Bpm.svelte";

  const { desk }: { desk: Desk } = $props();
  const w = $derived(preferences.words);
  const b = $derived(w.board);
  const { doc } = $derived(desk.draft);
  const setup = $derived(doc["setup.toml"]);
  const { clock } = $derived(setup);
  const mode = $derived(modeOf(setup));
  const rest = $derived(restingTempo(setup));
  const knob = $derived<Tempo | null>(typeof clock?.tempo === "object" ? clock.tempo : null);
  const from = $derived(knob?.from ?? clock?.from ?? "");
  const outputs = $derived(Object.entries(desk.hardware.outputs ?? {}));
  const following = $derived(followers(setup));
  const patches = $derived(countingPatches(doc));
  const knobs = $derived(controlsGiving(doc, "unipolar"));
  const devices = $derived(
    Object.entries(desk.hardware.inputs ?? {}).flatMap(([name, input]) =>
      isDevice(input) ? [name] : [],
    ),
  );
  const sources = $derived(mode === "knob" ? knobs : devices);

  const change = (make: (clock: NonNullable<Setup["clock"]>) => void, gesture = "") =>
    desk.draft.change((doc) => {
      const { clock } = doc["setup.toml"];
      if (clock) make(clock);
    }, gesture);
  function choose(mode: Mode) {
    const [first = "", ...others] = mode === "knob" ? knobs : devices;
    // Without a choice, nobody has to make it.
    desk.draft.change((doc) => setMode(doc, mode, others.length ? "" : first));
    taps = [];
  }
  const setRest = (bpm: number, goesOn = false) =>
    change((clock) => {
      if (typeof clock.tempo === "object") clock.tempo.default = tempoText(bpm);
      else clock.tempo = tempoText(bpm);
    }, goesOn ? "tempo" : "");
  const setEnd = (at: number, bpm: number) =>
    change((clock) => {
      if (typeof clock.tempo !== "object") return;
      const [low = "60bpm", high = "180bpm"] = clock.tempo.out ?? [];
      clock.tempo.out = at ? [low, tempoText(bpm)] : [tempoText(bpm), high];
    });
  const ends = $derived((knob?.out ?? ["60bpm", "180bpm"]).map(bpmOf));

  let taps = $state.raw<number[]>([]);
  /** Someone who has stopped for this long begins again. */
  const PAUSE = 2000;
  function tap(event: MouseEvent) {
    const last = taps.at(-1);
    const isFirst = last === undefined || event.timeStamp - last > PAUSE;
    taps = isFirst ? [event.timeStamp] : [...taps.slice(-7), event.timeStamp];
    const bpm = tapped(taps);
    if (bpm !== null) setRest(bpm, true);
  }
</script>

<div class="box">
  <p class="now">
    {#if mode !== "none"}<b>{rest}</b> <span>bpm</span>{/if}
    {#if from || mode === "none" || mode === "fixed"}{b.modeSays[mode](from)}{/if}
  </p>
  <div>
    <h2>{b.givenBy}</h2>
    <div class="segments" role="group" aria-label={b.givenBy}>
      {#each MODES as each (each)}
        <button
          aria-pressed={mode === each}
          disabled={(each === "none" && patches.length > 0 && mode !== "none") ||
            (each === "knob" && !knobs.length) ||
            (each === "device" && !devices.length)}
          onclick={() => mode !== each && choose(each)}>{b.modes[each]}</button
        >
      {/each}
    </div>
    {#if patches.length && mode !== "device"}
      <p class="small">{b.needed(w.and(patches))}</p>
    {/if}
  </div>
  {#if mode === "fixed"}
    <div class="line">
      <Bpm label={b.value} value={rest} onvalue={setRest} />
      <input
        type="range"
        min="20"
        max="300"
        value={rest}
        aria-label={b.value}
        oninput={({ currentTarget }) => setRest(currentTarget.valueAsNumber, true)}
      />
      <button class="plain" onclick={tap}>{b.tapTempo}</button>
      <span class="small">{taps.length === 1 || taps.length === 2 ? b.tapMore : b.tapHelp}</span>
    </div>
  {:else if mode !== "none"}
    <div class="line">
      <label class="field">
        {mode === "knob" ? b.knob : b.device}
        <select
          value={from}
          onchange={({ currentTarget }) =>
            change((clock) => {
              if (typeof clock.tempo === "object") clock.tempo.from = currentTarget.value;
              else clock.from = currentTarget.value;
            })}
        >
          <option value="" disabled>{b.pick}</option>
          {#each sources as name (name)}<option value={name}>{name}</option>{/each}
        </select>
      </label>
      {#if knob}
        <Bpm label={b.low} value={ends[0] ?? 60} onvalue={(bpm) => setEnd(0, bpm)} />
        <Bpm label={b.high} value={ends[1] ?? 180} onvalue={(bpm) => setEnd(1, bpm)} />
        <Bpm label={b.rest} value={rest} onvalue={setRest} />
      {:else}
        <Bpm label={b.until} value={rest} onvalue={setRest} />
      {/if}
    </div>
    {#if knob && ends[0] === ends[1]}<p>{b.sameEnds}</p>{/if}
    {#if mode === "device" && from}<p class="small">{b.deviceHelp(from)}</p>{/if}
  {/if}
  {#if mode !== "none"}
    <div class="part">
      <h2>{b.follows}</h2>
      <div class="two">
        <div>
          <b>{b.clockTo}</b>
          {#each outputs as [name, output] (name)}
            <label class="tick">
              <input
                type="checkbox"
                checked={following.includes(name)}
                onchange={({ currentTarget: { checked } }) =>
                  desk.draft.change((doc) =>
                    setFollowers(
                      doc,
                      outputs.flatMap(([other]) =>
                        (other === name ? checked : following.includes(other)) ? [other] : [],
                      ),
                    ),
                  )}
              />
              <Icon name={icon(output, output.type === "midi_din" ? "midi" : "usb")} />
              <span><b>{name}</b> {output.type === "midi_din" ? "DIN" : (output.device ?? "USB")}</span>
            </label>
          {/each}
          <p class="small">{b.clockHelp}</p>
        </div>
        <div>
          <b>{b.countIn}</b>
          {#each patches as patch (patch)}
            <p><a href={hashOf(patch)}>{patch}</a></p>
          {:else}
            <p>{b.noneYet}</p>
          {/each}
        </div>
      </div>
      {#if !following.length && !patches.length}<p>{b.nothingFollows}</p>{/if}
    </div>
    {#if following.length || clock?.play !== undefined}
      <div class="part">
        {#if mode === "device"}
          {#if from}<p>{b.devicePlays(from)}</p>{/if}
        {:else}
          <h2>{b.play}</h2>
          <p class="small">{b.playHelp}</p>
          <PickButton
            {desk}
            label={b.play}
            value={clock?.play ?? null}
            options={buttonsOf(doc)}
            none={b.noButton}
            onpick={(button) =>
              change((clock) => {
                if (button === null) delete clock.play;
                else clock.play = button;
              })}
          />
        {/if}
      </div>
    {/if}
  {/if}
</div>

<style>
  .now {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 4px 8px;
  }

  .now b,
  .now span {
    color: var(--duration);
  }

  .now b {
    font-size: 40px;
    line-height: 1.1;
    font-variant-numeric: tabular-nums;
  }

  .now span {
    margin-right: 8px;
    font-size: 18px;
  }

  .segments {
    margin: 6px 0;
    flex-wrap: wrap;
  }

  .segments button {
    flex-basis: 110px;
  }

  .line {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    gap: 10px 18px;
  }

  .line .field {
    flex: 1 1 200px;
    max-width: 320px;
  }

  .line .small {
    align-self: center;
  }

  input[type="range"] {
    flex: 1 1 160px;
    height: 44px;
    accent-color: var(--ink);
  }

  .part {
    padding-top: 16px;
    display: grid;
    gap: 6px;
    border-top: 1px solid var(--card-track);
  }

  .two {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 240px), 1fr));
    gap: 12px 24px;
  }

  a {
    display: inline-block;
    min-height: 32px;
    color: inherit;
  }
</style>
