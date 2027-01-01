<script lang="ts">
  import Help from "../Help.svelte";
  import Icon from "../Icon.svelte";
  import type { Input, Reads, Value } from "../lib/config";
  import {
    CONTROL_ICONS,
    PLAIN,
    SPEEDS,
    clicksOf,
    isKept,
    learned,
    makeEndless,
    makePlain,
    rawText,
    read,
    reverse,
  } from "../lib/control";
  import type { Desk } from "../lib/desk.svelte";
  import {
    brokenUses,
    canToggle,
    canWait,
    choicesOf,
    fits,
    freeName,
    isFree,
    isWired,
    keepBoth,
    kindOf,
    readAs,
    readings,
    reads,
    remove,
    rename,
    turns,
    unlink,
    usesOf,
  } from "../lib/doc";
  import { HELP, helpOfControl } from "../lib/help";
  import { isIcon } from "../lib/icons";
  import { type Given, chain, readSize } from "../lib/nodes";
  import { isFrom, isOf } from "../lib/ports";
  import { preferences } from "../lib/prefs.svelte";
  import { sentBy, valueText } from "../lib/studio";
  import Icons from "./Icons.svelte";
  import NameField from "./NameField.svelte";
  import Steps from "./Steps.svelte";
  import { deletedText, usesText } from "./uses";

  const { desk, name, input }: { desk: Desk; name: string; input: Input } = $props();
  const w = $derived(preferences.words);
  const config = $derived(desk.link.config);
  const { doc } = $derived(desk.draft);
  const kind = $derived(kindOf(input));
  const wired = $derived(isWired(input));
  /** Nothing of it can change. */
  const closed = $derived(wired && desk.locked);
  const encoder = $derived(turns(input));
  const icon = $derived(isIcon(input.icon) ? input.icon : PLAIN[kind]);
  const steps = $derived(input.through ?? []);

  const choices = $derived(config ? choicesOf(doc, name, config) : { names: [], size: 0 });
  /** Without a step, the positions that are read are those that come out. */
  const size = $derived(readSize(input, steps.length ? 0 : choices.size));
  const uses = $derived(config ? usesOf(doc, name, "inputs", config) : []);
  const bad = $derived(config ? brokenUses(doc, name, config) : []);

  const edit = (make: (item: Input) => void) => desk.edit("inputs", name, make);

  /** What it has sent since this panel is open. */
  let raw = $state<Value | undefined>(undefined);
  /** The last value that is not a release. */
  let kept = $state<Value | undefined>(undefined);
  let [lefts, rights] = $state([0, 0]);
  let teaching = $state<"right" | "left" | "failed" | null>(null);
  let right = $state(0);
  /** What the other way can send then. */
  let others = $state.raw<number[]>([]);
  let moving = $state(false);

  $effect(() =>
    desk.link.listen((heard) => {
      const applied = config?.files["hardware.toml"];
      const from = input.source ?? name;
      if (!applied || !isFrom(heard, from, doc, applied)) return;
      if (moving) {
        // Another message for the same control.
        const other = learned(from, heard);
        if (!other || isOf(heard, input)) return;
        moving = false;
        edit((item) => {
          const usual = reads(item);
          delete item.cc;
          delete item.note;
          item.type = other.type;
          item.channel = other.channel;
          if (other.cc !== undefined) item.cc = other.cc;
          if (other.note !== undefined) item.note = other.note;
          readAs(item, readings(item).includes(usual) ? usual : (readings(item)[0] ?? usual));
          if (other.type !== "cc") makePlain(item);
        });
        return;
      }
      if (!isOf(heard, input) || heard.value === undefined) return;
      raw = heard.value;
      if (teaching) return teach(Number(raw), heard.opposite ?? []);
      if (encoder) {
        const clicks = clicksOf(input, raw);
        if (clicks > 0) rights += clicks;
        else lefts -= clicks;
      }
      if (!isKept(input, raw)) kept = raw;
    }),
  );

  function teach(value: number, opposite: number[]) {
    if (teaching === "right") {
      right = value;
      others = opposite;
      teaching = others.length ? "left" : "failed";
    } else if (teaching === "left" && value !== right) {
      const isPair = others.includes(value);
      teaching = isPair ? null : "failed";
      if (isPair) edit((item) => makeEndless(item, right, value));
    }
  }

  /** What the engine gives in the end, as long as the draft is the same. */
  const live = $derived.by((): Given | null => {
    const value = desk.link.live?.values[name];
    if (value === undefined || config?.inputs[name] !== kind) return null;
    return { kind, value: Number(value), size };
  });
  const now = $derived(read(input, kept, size) ?? (steps.length ? null : live));
  const after = $derived.by(() => {
    if (!steps.length) return null;
    return now ? (chain(steps, now).at(-1)?.to ?? null) : live;
  });
  const said = ({ kind, value }: Given, isLast: boolean) =>
    valueText(kind, kind === "on_off" ? value >= 0.5 : value, isLast ? choices.names : [], w);
  const bar = $derived.by(() => {
    if (!now || (now.kind !== "unipolar" && now.kind !== "bipolar")) return null;
    return Math.min(1, Math.max(0, now.kind === "bipolar" ? (now.value + 1) / 2 : now.value));
  });

  const about = $derived((as: Reads) =>
    (input.type === "note" ? w.devices.hits[as] : undefined) ?? w.devices.readings[as],
  );
  const asIf = $derived((as: Reads) => {
    if (as === reads(input)) return now;
    const other: Input = { ...input, as };
    return read(other, kept, readSize(other, choices.size));
  });

  /** As it was when all its links were right. */
  const before = $derived.by(() => {
    if (!bad.length || !config) return undefined;
    const was = desk.draft.past.findLast(
      ({ doc: past }) =>
        past["hardware.toml"].inputs?.[name] !== undefined && !brokenUses(past, name, config).length,
    );
    return was?.doc["hardware.toml"].inputs?.[name];
  });
  const other = $derived(freeName(doc, name, "inputs"));

  const flags = $derived([
    ...(canWait(input) || input.pickup ? [["pickup", w.devices.pickup, w.devices.pickupHelp]] : []),
    ...(canToggle(input) || input.toggle ? [["toggle", w.devices.toggle, w.devices.toggleHelp]] : []),
    ...(wired ? [] : [["exclusive", w.devices.exclusive, w.devices.exclusiveHelp]]),
  ] as ["pickup" | "toggle" | "exclusive", string, string][]);

  const deleted = $derived.by(() => {
    const routes = uses.filter(({ holds }) => holds).map((use) => usesText(use, w, false));
    return deletedText(0, uses.length, routes, w);
  });
</script>

{#snippet number(
  title: string,
  help: string,
  value: number,
  [min, max]: [number, number],
  onnumber: (value: number) => void,
)}
  <label class="setting">
    <span>{title}<span class="small">{help}</span></span>
    <input
      class="entry"
      type="number"
      {min}
      {max}
      {value}
      onchange={({ currentTarget }) => {
        const typed = currentTarget.valueAsNumber;
        if (Number.isInteger(typed) && typed >= min && typed <= max) onnumber(typed);
        else currentTarget.value = `${value}`;
      }}
    />
  </label>
{/snippet}

<div class="titled">
  <h2><Icon name={icon} color="var(--{kind})" />{name}</h2>
  <!-- There is nothing to wire any more in a box that is finished. -->
  <Help page={closed ? HELP.lock : helpOfControl(input)} about={name} />
</div>

<div class="meter">
  <div class="line">
    <span>{w.devices.itSends}</span>
    <span class="end">{w.devices.reads}</span>
    <span>{#if raw === undefined}{w.devices.nothingYet}{:else}<code>{rawText(input, raw, w)}</code>{/if}</span>
    <b class="end">{now ? said(now, !steps.length) : "—"}</b>
    {#if steps.length}
      <span class="then">{w.devices.transformed}</span>
      <b class="end then">{after ? said(after, true) : "—"}</b>
    {/if}
  </div>
  {#if bar !== null}
    <div class="track"><span style:width="{bar * 100}%"></span></div>
  {/if}
  {#if encoder}
    <div class="line">
      <span class="small">{w.devices.counted(lefts, rights)}</span>
      <button class="quiet end" onclick={() => ([lefts, rights] = [0, 0])}>
        {w.devices.countAgain}
      </button>
    </div>
  {/if}
</div>

{#if closed}
  <div>
    <p>{w.devices.builtIn}</p>
    <button class="plain see" onclick={() => desk.choose("pi")}>{w.devices.seeBox}</button>
  </div>
  <div>
    <h3>{w.devices.isReadAs}</h3>
    <b>{about(reads(input))[0]}</b> <span class="small">{about(reads(input))[1]}</span>
  </div>
{:else}
  <div>
    <h3>{w.devices.readAs}</h3>
    <div class="reads">
      {#each readings(input) as as (as)}
        {const value = $derived(asIf(as))}
        <button aria-pressed={reads(input) === as} onclick={() => edit((item) => readAs(item, as))}>
          <Icon name={PLAIN[as]} color="var(--{as})" />
          <span><b>{about(as)[0]}</b><span>{about(as)[1]}</span></span>
          <b class="value">{value ? said(value, !steps.length) : ""}</b>
        </button>
      {/each}
    </div>
  </div>

  {#if input.type === "note" && input.as === "unipolar"}
    {const zero = $derived(input.release === "zero")}
    <div>
      <h3>{w.devices.onRelease}</h3>
      <div class="segments">
        <button aria-pressed={!zero} onclick={() => edit((item) => delete item.release)}>
          {w.devices.keepValue}
        </button>
        <button aria-pressed={zero} onclick={() => edit((item) => (item.release = "zero"))}>
          {w.devices.toZero}
        </button>
      </div>
      <p class="small">{zero ? w.devices.toZeroHelp : w.devices.keepValueHelp}</p>
    </div>
  {/if}

  {#if encoder}
    {const across = $derived(input.steps ?? 64)}
    <div>
      <h3>{w.devices.rotation}</h3>
      {#if reads(input) === "selector"}
        <p>{w.devices.onePlace}</p>
      {:else}
        {@render number(
          w.devices.across,
          w.devices.acrossHelp(w.percent(100 / across, 1)),
          across,
          [1, 1000],
          (steps) => edit((item) => (item.steps = steps)),
        )}
        <div class="segments">
          {#each Object.entries(SPEEDS) as [speed, count] (speed)}
            <button aria-pressed={across === count} onclick={() => edit((item) => (item.steps = count))}>
              {w.devices.speeds[speed as keyof typeof SPEEDS]}
            </button>
          {/each}
        </div>
      {/if}
      {#if input.type === "encoder"}
        <label class="setting">
          <span>
            {w.devices.perPulse}<span class="small">{w.devices.perPulseHelp}</span>
          </span>
          <select
            class="entry"
            value={input.clicks_per_pulse ?? 1}
            onchange={({ currentTarget }) =>
              edit((item) => {
                item.clicks_per_pulse = Number(currentTarget.value);
                if (item.clicks_per_pulse === 1) delete item.clicks_per_pulse;
              })}
          >
            {#each [1, 2, 4] as count (count)}<option value={count}>{count}</option>{/each}
          </select>
        </label>
      {/if}
      <div class="setting">
        <span class="small">{w.devices.reverseHelp}</span>
        <button class="plain" onclick={() => edit(reverse)}>{w.devices.reverse}</button>
      </div>
    </div>
  {/if}

  <Steps {desk} {name} {input} {now} {size} names={choices.names} />
{/if}

<div>
  <h3>{w.devices.links}</h3>
  {#if uses.length}
    <ul>
      {#each uses as use, place (place)}
        {const isBad = $derived(!fits(kind, use.needs))}
        <li class={{ wrong: isBad }}>
          {usesText(use, w)}{#if isBad}, {w.devices.needs(w.types[use.needs])}{/if}
        </li>
      {/each}
    </ul>
  {:else}
    <p>{w.devices.noLinks}</p>
  {/if}
  {#if bad.length && !closed}
    <div class="ways">
      {#if before}
        <button
          class="plain"
          onclick={() => {
            const was = before;
            desk.change((doc) => keepBoth(doc, name, was, other));
            desk.choose({ side: "inputs", name: other });
          }}>{w.devices.keepBoth(other)}</button
        >
      {/if}
      <button
        class="plain"
        onclick={() =>
          desk.change((doc, config) =>
            unlink(doc, name, "inputs", config, (needs) => !fits(kind, needs)),
          )}>{w.devices.cutLinks}</button
      >
    </div>
  {/if}
</div>

{#if !closed}
  <div>
    {#each flags as [flag, title, help] (flag)}
      <label class="setting">
        <input
          type="checkbox"
          checked={input[flag] ?? false}
          onchange={({ currentTarget }) =>
            edit((item) => {
              if (currentTarget.checked) item[flag] = true;
              else delete item[flag];
            })}
        />
        <span>{title}<span class="small">{help}</span></span>
      </label>
    {/each}
    {#if input.type === "cc"}
      <label class="setting">
        <input
          type="checkbox"
          checked={encoder || teaching !== null}
          onchange={({ currentTarget }) => {
            teaching = currentTarget.checked ? "right" : null;
            if (!currentTarget.checked) edit(makePlain);
          }}
        />
        <span>
          {w.devices.endless}
          <span class="small">
            {input.right !== undefined && input.left !== undefined
              ? w.devices.sides(input.right, input.left)
              : w.devices.endlessHelp}
          </span>
        </span>
      </label>
      {#if teaching}
        <div class="meter" role="status">
          {#if teaching === "failed"}
            <p>{w.devices.notClicks}</p>
          {:else}
            <b>{teaching === "right" ? w.devices.teachRight : w.devices.teachLeft}</b>
            {#if teaching === "left"}<p class="small">{w.devices.taught(right)}</p>{/if}
          {/if}
          <button class="plain" onclick={() => (teaching = null)}>{w.devices.cancel}</button>
        </div>
      {/if}
    {/if}
    {#if input.type === "switch"}
      {@render number(
        w.devices.bounce,
        w.devices.bounceHelp,
        input.debounce_ms ?? 10,
        [0, 1000],
        (time) => edit((item) => (item.debounce_ms = time)),
      )}
    {/if}
    {#if input.type === "adc"}
      {@render number(
        w.devices.shaking,
        w.devices.shakingHelp,
        input.deadband ?? 4,
        [0, 1023],
        (width) => edit((item) => (item.deadband = width)),
      )}
    {/if}
  </div>

  <div>
    <h3>{w.devices.origin}</h3>
    {#if moving}
      <div class="meter" role="status">
        <b>{w.devices.move}</b>
        <p class="small">{w.devices.moveHelp}</p>
        <button class="plain" onclick={() => (moving = false)}>{w.devices.cancel}</button>
      </div>
    {:else}
      <div class="setting">
        <span>
          <code>{sentBy(input, w)}</code>
          {#if !wired}{w.channel(input.channel ?? 1)}, {input.source}{/if}
        </span>
        {#if !wired}
          <button class="plain" onclick={() => (moving = true)}>{w.devices.change}</button>
        {/if}
      </div>
    {/if}
  </div>
  <NameField
    {name}
    isTaken={(other) => !isFree(doc, other, "inputs")}
    onname={(to) => {
      desk.change((doc, config) => rename(doc, name, to, "inputs", config));
      desk.choose({ side: "inputs", name: to });
    }}
  />
  <Icons
    icons={CONTROL_ICONS}
    chosen={icon}
    onicon={(icon) => edit((item) => (item.icon = icon))}
  />
  <div>
    <button
      class="danger"
      onclick={() => {
        desk.change((doc, config) => remove(doc, name, "inputs", config));
        desk.choose(null);
      }}>{w.devices.remove}</button
    >
    <p class="small">{deleted}</p>
  </div>
{/if}

<style>
  .meter {
    padding: 12px 14px;
    display: grid;
    gap: 8px;
    justify-items: start;
    border-radius: 6px;
    background: var(--card);
  }

  .meter p {
    margin: 0;
  }

  .line {
    width: 100%;
    display: grid;
    grid-template-columns: 1fr auto;
    align-items: center;
    row-gap: 2px;
    font-variant-numeric: tabular-nums;
  }

  .end {
    text-align: right;
  }

  .then {
    margin-top: 4px;
    padding-top: 6px;
    border-top: 1px solid var(--line);
  }

  .track {
    width: 100%;
    height: 8px;
    border-radius: 4px;
    background: var(--card-track);
    overflow: hidden;
  }

  .track span {
    display: block;
    height: 100%;
    background: var(--ink);
  }

  .see {
    margin-top: 8px;
  }

  .reads {
    display: grid;
    gap: 6px;
  }

  .reads button {
    min-height: 52px;
    padding: 4px 14px;
    display: flex;
    align-items: center;
    gap: 14px;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--card);
    text-align: left;
    line-height: 1.25;
  }

  .reads button[aria-pressed="true"] {
    padding: 2px 12px;
    border: 3px solid var(--ink);
  }

  .reads span span {
    display: block;
    font-size: 14px;
    color: var(--ink-2);
  }

  .value {
    margin-left: auto;
    font-variant-numeric: tabular-nums;
  }

  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    line-height: 1.7;
  }

  .wrong {
    color: var(--bad);
    font-weight: 500;
  }

  .ways {
    margin-top: 8px;
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .ways button {
    text-align: left;
  }
</style>
