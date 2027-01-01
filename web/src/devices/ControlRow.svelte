<script lang="ts">
  import Icon from "../Icon.svelte";
  import type { Input } from "../lib/config";
  import { PLAIN } from "../lib/control";
  import type { Desk } from "../lib/desk.svelte";
  import { isWired, kindOf } from "../lib/doc";
  import { isIcon } from "../lib/icons";
  import { preferences } from "../lib/prefs.svelte";
  import { positionNames, sentBy, valueText } from "../lib/studio";

  const { desk, name, input }: { desk: Desk; name: string; input: Input } = $props();
  const w = $derived(preferences.words);
  const kind = $derived(kindOf(input));
  /** What the engine gives, as it knows this control. */
  const value = $derived.by(() => {
    const now = desk.link.live?.values[name];
    const { config } = desk.link;
    const applied = config?.inputs[name];
    if (now === undefined || !config || !applied) return null;
    return valueText(applied, now, positionNames(config, name), w);
  });
  const broken = $derived(desk.broken[name] ?? 0);
  const wired = $derived(isWired(input));
</script>

<div class={["row", { chosen: desk.isChosen("inputs", name) }]}>
  <button
    class="choose"
    aria-pressed={desk.isChosen("inputs", name)}
    onclick={() => desk.choose({ side: "inputs", name })}
  >
    <Icon name={isIcon(input.icon) ? input.icon : PLAIN[kind]} color="var(--{kind})" />
    <b>
      {name}
      {#if broken}<span class="broken">{w.devices.brokenLinks(broken)}</span>{/if}
    </b>
    <span class={["value", { known: value !== null }]}>{value ?? "—"}</span>
    <span class="where">
      {#if !(wired && desk.locked)}
        <code>{sentBy(input, w)}</code>
        {input.source === undefined ? "" : w.channel(input.channel ?? 1)}
      {/if}
    </span>
  </button>
  {#if !wired}
    {const says = $derived(input.exclusive ? w.filtered : w.shared)}
    <button
      class="filter"
      aria-pressed={input.exclusive ?? false}
      aria-label="{name}, {says}"
      title={says}
      onclick={() =>
        desk.edit("inputs", name, (item) => {
          if (item.exclusive) delete item.exclusive;
          else item.exclusive = true;
        })}
    >
      <Icon
        name={input.exclusive ? "funnel" : "nofunnel"}
        color={input.exclusive ? "var(--ink)" : "var(--tech)"}
        size={18}
      />
    </button>
  {/if}
</div>

<style>
  .row {
    display: flex;
    container-type: inline-size;
  }

  .chosen {
    background: var(--tint);
  }

  button {
    min-height: 44px;
    padding: 0;
    border: 0;
    background: transparent;
  }

  .choose {
    flex: 1;
    min-width: 0;
    padding-left: 18px;
    display: grid;
    grid-template-columns: 22px minmax(0, 1fr) 108px 150px;
    align-items: center;
    gap: 10px;
    text-align: left;
    line-height: 1.2;
  }

  b {
    overflow-wrap: anywhere;
  }

  .broken {
    display: block;
    font-size: 14px;
    font-weight: 500;
    color: var(--bad);
  }

  .value {
    font-variant-numeric: tabular-nums;
    color: var(--tech);
    overflow-wrap: anywhere;
  }

  .known {
    color: var(--ink);
  }

  .where {
    font-size: 15px;
    color: var(--ink-2);
  }

  .filter {
    flex: none;
    width: 44px;
    margin-right: 8px;
    display: grid;
    place-items: center;
  }

  /* Wired: nothing to filter, but the columns stay in line. */
  .choose:last-child {
    margin-right: 52px;
  }

  /* On a phone, or beside a panel: the name keeps its room. */
  @container (max-width: 500px) {
    .choose {
      min-height: 52px;
      padding-left: 14px;
      grid-template-columns: 22px minmax(0, 1fr) auto;
      gap: 0 12px;
    }

    .choose:last-child {
      margin-right: 14px;
    }

    .where {
      grid-column: 2;
      grid-row: 2;
      font-size: 14px;
    }

    .where :global(code) {
      padding-left: 0;
      background: none;
    }

    .where:empty {
      display: none;
    }

    .choose > :global(svg),
    .value {
      grid-row: 1 / span 2;
    }
  }
</style>
