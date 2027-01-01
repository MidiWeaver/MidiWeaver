<!-- One block of messages: a sound, and its settings. -->
<script lang="ts">
  import Percent from "../devices/Percent.svelte";
  import { type Send, list } from "../lib/config";
  import type { Desk } from "../lib/desk.svelte";
  import { ccReads } from "../lib/doc";
  import { bankPair } from "../lib/patch-edit";
  import { preferences } from "../lib/prefs.svelte";

  interface Props {
    desk: Desk;
    send: Send;
    onsend: (send: Send, gesture?: string) => void;
    ondone: () => void;
    ondrop: () => void;
  }
  const { desk, send, onsend, ondone, ondrop }: Props = $props();
  const w = $derived(preferences.words);
  const b = $derived(w.board);
  const outputs = $derived(Object.keys(desk.hardware.outputs ?? {}));
  const names = $derived(list(send.to));
  const ccs = $derived(Object.entries(send.cc ?? {}));
  let number = $state("");
  const cc = $derived(/^\d+$/.test(number) ? Number(number) : null);

  /** Why this CC cannot be added. */
  const refused = $derived.by(() => {
    if (cc === null) return "";
    if (cc > 127) return b.ccRange;
    if (cc === 0 || cc === 32) return b.ccBank;
    if (ccReads(cc) === null) return b.ccRefused(cc);
    return send.cc?.[cc] === undefined ? "" : b.ccTwice(cc);
  });
  /** The pan goes from left to right, with 0 in the middle. */
  const lowest = (cc: string) => (ccReads(Number(cc)) === "bipolar" ? -1 : 0);
  const isLow = (number: number) => number >= 0 && number <= 127 && Number.isInteger(number);

  type Typing = Event & { currentTarget: HTMLInputElement };
  function setTo(name: string, isOn: boolean) {
    const to = outputs.filter((other) => (other === name ? isOn : names.includes(other)));
    const [first] = to;
    if (first !== undefined) onsend({ ...send, to: to.length > 1 ? to : first });
  }
  function setProgram(event: Typing) {
    const { program, ...rest } = send;
    const { value, valueAsNumber } = event.currentTarget;
    if (value === "" && !event.currentTarget.validity.badInput) onsend(rest);
    else if (isLow(valueAsNumber)) onsend({ ...send, program: valueAsNumber });
    else event.currentTarget.value = `${program ?? ""}`;
  }
  function setBank(event: Typing, at: number) {
    const pair = bankPair(send.bank);
    const typed = event.currentTarget.valueAsNumber;
    if (!isLow(typed)) event.currentTarget.value = `${pair[at]}`;
    else {
      pair[at] = typed;
      onsend({ ...send, bank: pair });
    }
  }
  const setCc = (cc: string, value: number | boolean, gesture = "") =>
    onsend({ ...send, cc: { ...send.cc, [cc]: value } }, gesture);
  function dropCc(cc: string) {
    const { [cc]: _, ...others } = send.cc ?? {};
    const { cc: _all, ...rest } = send;
    onsend(Object.keys(others).length ? { ...rest, cc: others } : rest);
  }
  function add(event: SubmitEvent) {
    event.preventDefault();
    if (cc === null || refused) return;
    const kind = ccReads(cc);
    setCc(`${cc}`, kind === "on_off" ? true : kind === "bipolar" ? 0 : 0.5);
    number = "";
  }
</script>

<div class="editor">
  <div class="line">
    <fieldset>
      <legend>{b.sendTo}</legend>
      {#each outputs as name (name)}
        <label>
          <input
            type="checkbox"
            checked={names.includes(name)}
            disabled={names.length === 1 && names[0] === name}
            onchange={({ currentTarget }) => setTo(name, currentTarget.checked)}
          />
          {name}
        </label>
      {/each}
    </fieldset>
    <label class="field">
      {b.channel}
      <select
        value={send.channel}
        onchange={({ currentTarget }) =>
          onsend({ ...send, channel: Number(currentTarget.value) })}
      >
        {#each { length: 16 }, at}<option value={at + 1}>{at + 1}</option>{/each}
      </select>
    </label>
  </div>
  <div class="line">
    <label class="field">
      {b.program}
      <input type="number" min="0" max="127" value={send.program ?? ""} onchange={setProgram} />
    </label>
    {#if send.bank === undefined}
      <button class="quiet" onclick={() => onsend({ ...send, bank: [0, 0] })}>{b.addBank}</button>
    {:else}
      {#each [b.coarse, b.fine] as part, at (at)}
        <label class="field">
          {b.bank} {part}
          <input
            type="number"
            min="0"
            max="127"
            value={bankPair(send.bank)[at]}
            onchange={(event) => setBank(event, at)}
          />
        </label>
      {/each}
      <button
        class="quiet"
        onclick={() => {
          const { bank: _, ...rest } = send;
          onsend(rest);
        }}>{b.dropBank}</button
      >
    {/if}
  </div>
  <p class="small">{send.program === undefined ? b.programNone : b.programHelp(send.program, send.program + 1)}</p>
  <div>
    <b>{b.sound}</b>
    {#each ccs as [cc, value] (cc)}
      <div class="cc">
        <span><code>CC {cc}</code> <span class="small">{b.ccs[Number(cc)] ?? b.ccFree}</span></span>
        {#if typeof value === "boolean"}
          <span class="segments" role="group" aria-label="CC {cc}">
            {#each [false, true] as each (each)}
              <button aria-pressed={value === each} onclick={() => setCc(cc, each)}>
                {each ? w.on : w.off}
              </button>
            {/each}
          </span>
        {:else}
          <span class="level">
            <input
              type="range"
              min={lowest(cc)}
              max="1"
              step="0.01"
              {value}
              aria-label="CC {cc}"
              oninput={({ currentTarget }) => setCc(cc, currentTarget.valueAsNumber, cc)}
            />
            <Percent
              {value}
              label="CC {cc}"
              onvalue={(value) => setCc(cc, Math.min(1, Math.max(lowest(cc), value)))}
            />
          </span>
        {/if}
        <button class="out" aria-label={b.takeOut(`CC ${cc}`)} title={b.takeOut(`CC ${cc}`)} onclick={() => dropCc(cc)}>
          <svg aria-hidden="true" width="14" height="14" viewBox="0 0 14 14">
            <path d="M2 2L12 12M12 2L2 12" />
          </svg>
        </button>
      </div>
    {/each}
    <form class="line" onsubmit={add}>
      <input
        class="entry"
        inputmode="numeric"
        placeholder="CC"
        aria-label={b.ccNumber}
        bind:value={number}
      />
      <button class="plain" disabled={cc === null || refused !== ""}>{b.addCc}</button>
      <span class={["small", { wrong: refused }]} role="status">
        {refused || (cc === null ? b.ccHelp : (b.ccs[cc] ?? b.ccFree))}
      </span>
    </form>
  </div>
  <div class="line">
    <button class="main" onclick={ondone}>{b.doneSend}</button>
    <button class="danger" onclick={ondrop}>{b.dropSend}</button>
  </div>
</div>

<style>
  .editor {
    padding: 4px 0 8px;
    display: grid;
    gap: 12px;
  }

  .line {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    gap: 8px 14px;
  }

  form.line {
    margin-top: 8px;
    align-items: center;
  }

  fieldset {
    flex: 1;
    margin: 0;
    padding: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 0 18px;
    border: 0;
    font-weight: 500;
  }

  fieldset label {
    min-height: 44px;
    display: flex;
    align-items: center;
    gap: 8px;
  }

  input[type="checkbox"] {
    width: 20px;
    height: 20px;
    margin: 0;
    accent-color: var(--ink);
  }

  .field {
    width: 96px;
  }

  .cc {
    margin-top: 6px;
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1.4fr) 36px;
    align-items: center;
    gap: 8px;
  }

  .cc .small {
    display: block;
  }

  .level {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  input[type="range"] {
    flex: 1;
    min-width: 40px;
    accent-color: var(--ink);
  }

  .out {
    height: 44px;
    padding: 0;
    display: grid;
    place-items: center;
    border: 0;
    background: transparent;
  }

  svg {
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
    stroke-linecap: round;
  }

  p {
    margin: -4px 0 0;
  }

  .wrong {
    font-weight: 500;
    color: var(--bad);
  }
</style>
