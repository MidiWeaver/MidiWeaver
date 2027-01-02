<script lang="ts">
  import Icon from "./Icon.svelte";
  import Plug from "./Plug.svelte";
  import LogOpen from "./log/Open.svelte";
  import { PI } from "./lib/log";
  import type { Board } from "./lib/board.svelte";
  import type { Config } from "./lib/config";
  import { preferences } from "./lib/prefs.svelte";
  import { buttonsOf } from "./lib/routes";
  import { type Row, type Studio, positionNames, valueText } from "./lib/studio";
  import GroupEditor from "./setup/GroupEditor.svelte";

  interface Props {
    board: Board;
    config: Config;
    studio: Studio;
  }
  const { board, config, studio }: Props = $props();
  const { choice, targets } = $derived(board);
  const { link } = $derived(board.desk);
  const w = $derived(preferences.words);
  const locked = $derived(config.files["hardware.toml"].locked ?? false);
  const names = $derived(
    Object.fromEntries(Object.keys(config.inputs).map((name) => [name, positionNames(config, name)])),
  );

  const control = (row: { id: string }) => row.id.slice(2);
  const value = (name: string) => link.live?.values[name];
  /** Shown for a while when it moves, and as long as the control is chosen. */
  function shown(row: Pick<Row, "id" | "kind">): string {
    const name = control(row);
    const now = value(name);
    if (now === undefined || !(link.moved.names[name] || choice.chosen === row.id)) return "";
    return valueText(row.kind, now, names[name] ?? [], w);
  }
  function bar(row: Row): { left: string; width: string } | null {
    const now = value(control(row));
    if (typeof now !== "number" || row.kind === "selector") return null;
    const clamp = (share: number) => Math.min(Math.max(share, 0), 1);
    const at = row.kind === "bipolar" ? clamp((now + 1) / 2) : clamp(now);
    const from = row.kind === "bipolar" ? 0.5 : 0;
    return { left: `${Math.min(at, from) * 100}%`, width: `${Math.abs(at - from) * 100}%` };
  }
  const isAway = (name: string | null) =>
    name !== null && link.engine?.devices?.[`input ${name}`] === null;
</script>

{#each studio.devices as device (device.id)}
  {const away = $derived(isAway(device.name))}
  <section class={["card", { dim: !choice.opens(device.id), chosen: choice.lit }]}>
    <button class={["bar", { away }]} {...choice.of(device.id)}>
      <Icon name={device.icon} />
      <b>{device.name ?? (locked ? w.builtIn : "Raspberry Pi")}</b>
      <span>{away ? w.away : device.port}</span>
    </button>
    <LogOpen
      log={board.desk.log}
      device={device.name === null ? PI : `input ${device.name}`}
      name={device.name ?? (locked ? w.builtIn : "Raspberry Pi")}
    />
    {#each device.rows as row (row.id)}
      {const target = $derived(targets.get(row.id))}
      {const now = $derived(shown(row))}
      {const level = $derived(bar(row))}
      <div class={["row", { dim: !choice.shows(row.id) }]}>
        <button
          class={{ pointed: choice.pointed === row.id || board.source?.id === row.id, aim: target }}
          data-target={target ? row.id : undefined}
          {...choice.of(row.id)}
        >
          <Icon name={row.icon} color="var(--{row.kind})" />
          <b>{row.name}</b>
          <span class="text">
            {#if target}
              <b class="now">{target.how}</b>
            {:else if now}
              <b class="now">{now}</b>
            {:else}
              {#if row.code}<code>{row.code}</code>{/if}
              {row.text}
            {/if}
          </span>
          {#if row.exclusive !== null}
            <span class="filter" title={row.exclusive ? w.filtered : w.shared}>
              <Icon
                name={row.exclusive ? "funnel" : "nofunnel"}
                color={row.exclusive ? "var(--ink)" : "var(--tech)"}
                size={18}
              />
              <span class="said">{row.exclusive ? w.filtered : w.shared}</span>
            </span>
          {/if}
        </button>
        {#if level}
          <span class="level" aria-hidden="true" style:--color="var(--{row.kind})">
            <span style:left={level.left} style:width={level.width}></span>
          </span>
        {/if}
        <Plug
          id={row.id}
          kind={row.kind}
          right
          on={value(control(row)) === true || link.heard.names[control(row)] === true}
          ondrag={(event) => board.drag(board.control(row), event)}
        />
      </div>
    {/each}
  </section>
{/each}

{#each studio.groups as group (group.id)}
  {const target = $derived(targets.get(group.id))}
  {const isChosen = $derived(choice.chosen === group.id && !board.isBusy)}
  <section class={["card", { dim: !choice.shows(group.id), chosen: choice.lit }]}>
    <div class="row head">
      <button
        class={{
          pointed: choice.pointed === group.id || board.source?.id === group.id,
          aim: target,
        }}
        data-target={target ? group.id : undefined}
        {...choice.of(group.id)}
      >
        <Icon name="selector" color="var(--selector)" />
        <b>{group.name}</b>
        <span class="text">
          {#if target}
            <b class="now">{target.how}</b>
          {:else if shown({ id: group.id, kind: "selector" })}
            <b class="now">{shown({ id: group.id, kind: "selector" })}</b>
          {:else}
            {w.buttons(group.rows.length)}
          {/if}
        </span>
      </button>
      <Plug
        id={group.id}
        kind="selector"
        right
        ondrag={(event) => board.drag(board.control(group), event)}
      />
    </div>
    {#if isChosen}
      <GroupEditor {board} name={group.name} />
    {:else}
      {#each group.rows as row (row.id)}
        <div class={["row small", { dim: !choice.shows(row.id) }]}>
          <button class={{ pointed: choice.pointed === row.id }} {...choice.of(row.id)}>
            <span class="name">{row.name}</span>
            <span class="text">{w.picks(row.position)}</span>
          </button>
        </div>
      {/each}
    {/if}
  </section>
{/each}
{#if !board.source && buttonsOf(board.desk.draft.doc).length}
  <button class="group" onclick={() => board.group()}>{w.board.group}</button>
{/if}

<style>
  .group {
    min-height: 48px;
    border: 1px dashed var(--ink);
    border-radius: 8px;
    background: transparent;
  }

  .head {
    border-bottom: 1px solid var(--card-track);
  }

  .row.small button {
    min-height: 34px;
    padding-left: 50px;
  }

  .name {
    overflow-wrap: anywhere;
  }

  .now {
    color: var(--ink);
    font-variant-numeric: tabular-nums;
  }

  .filter {
    flex: none;
    display: grid;
  }

  .level {
    position: absolute;
    left: 18px;
    right: 18px;
    bottom: 3px;
    height: 3px;
    border-radius: 2px;
    background: var(--card-track);
    pointer-events: none;
    overflow: hidden;
  }

  .level span {
    position: absolute;
    top: 0;
    bottom: 0;
    background: var(--color);
  }
</style>
