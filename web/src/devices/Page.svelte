<script lang="ts">
  import { MediaQuery } from "svelte/reactivity";
  import Icon from "../Icon.svelte";
  import Problems from "../Problems.svelte";
  import type { Desk } from "../lib/desk.svelte";
  import { isDevice, isWired } from "../lib/doc";
  import { shortName } from "../lib/ports";
  import { preferences } from "../lib/prefs.svelte";
  import AddUsb from "./AddUsb.svelte";
  import AddWired from "./AddWired.svelte";
  import ControlPanel from "./ControlPanel.svelte";
  import ControlRow from "./ControlRow.svelte";
  import DeviceCard from "./DeviceCard.svelte";
  import DevicePanel from "./DevicePanel.svelte";
  import FileText from "./FileText.svelte";
  import PiPanel from "./PiPanel.svelte";

  const { desk }: { desk: Desk } = $props();
  const w = $derived(preferences.words);
  /** Too narrow for both: the panel takes the place of the list. The styles use
   * it too. */
  const narrow = new MediaQuery("max-width: 1079px");
  const { draft } = $derived(desk);

  const wired = $derived(
    Object.entries(desk.hardware.inputs ?? {}).filter(([, input]) => isWired(input)),
  );
  const chosen = $derived(desk.chosen);
  const item = $derived(
    typeof chosen === "object" && chosen ? desk.hardware[chosen.side]?.[chosen.name] : undefined,
  );
  const isOpen = $derived(desk.adding !== null || chosen !== null);
  const problem = $derived(desk.link.ports?.problem);

  let panel = $state<HTMLElement>();
  $effect(() => {
    void chosen;
    void desk.adding;
    // Another thing starts at its top.
    if (narrow.current) window.scrollTo(0, 0);
    else panel?.scrollTo(0, 0);
  });
</script>

<main id="devices" class={{ open: isOpen }}>
  {#if !narrow.current || !isOpen}
    <div class="list">
      {#if draft.outdated}
        <section class="note" role="alert">
          <b>{w.devices.outdated}</b>
          <p>{w.devices.outdatedHelp}</p>
          <button class="plain" onclick={() => draft.restart()}>{w.devices.restart}</button>
        </section>
      {/if}
      {#if draft.failed}
        <section class="note" role="alert"><b>{w.devices.failed}</b><p>{draft.failed}</p></section>
      {/if}
      {#if draft.errors.length}
        <Problems
          title={w.devices.cannotApply}
          help={w.devices.cannotApplyHelp}
          problems={draft.errors}
        />
      {/if}
      <p class="all">{w.devices.allScenes}</p>
      {#if problem}
        <p class="note" role="status"><b>{w.devices.noMidi}</b> : {problem}</p>
      {/if}
      {#if desk.fresh.length}
        <section class="fresh" aria-label={w.devices.fresh}>
          <b>{desk.fresh.length > 1 ? w.devices.fresh : w.devices.freshOne}</b>
          {#each desk.fresh as port, place (place)}
            {const name = $derived(shortName(desk.link.ports?.midi ?? [], port))}
            <span class="one">
              <Icon name="usb" />
              <span>{name}</span>
              <button
                class="plain"
                aria-label="{w.devices.add} {name}"
                onclick={() => desk.add({ what: "usb", port })}
              >
                {w.devices.add}
              </button>
            </span>
          {/each}
        </section>
      {/if}
      <div class="sides">
        <section aria-label={w.inputs}>
          <h1>{w.inputs}</h1>
          {#each desk.devices.filter(({ side }) => side === "inputs") as device (device.name)}
            <DeviceCard {desk} {...device} />
          {/each}
          <section class={["card", { chosen: !desk.adding && chosen === "pi" }]}>
            <button
              class="bar"
              aria-pressed={!desk.adding && chosen === "pi"}
              onclick={() => desk.choose("pi")}
            >
              <Icon name="pi" />
              <b>{desk.locked ? w.builtIn : "Raspberry Pi"}</b>
              {#if desk.locked}
                <span class="lock"><Icon name="lock" size={18} />{w.devices.locked}</span>
              {/if}
            </button>
            {#each wired as [name, input] (name)}<ControlRow {desk} {name} {input} />{/each}
            {#if !desk.locked}
              <button class="quiet" onclick={() => desk.add({ what: "wired" })}>
                {w.devices.wiredTitle}
              </button>
            {/if}
          </section>
          <button class="dashed" onclick={() => desk.add({ what: "usb", port: null })}>
            {w.devices.usbTitle}
          </button>
        </section>
        <section aria-label={w.outputs}>
          <h1>{w.outputs}</h1>
          {#each desk.devices.filter(({ side }) => side === "outputs") as device (device.name)}
            <DeviceCard {desk} {...device} />
          {/each}
        </section>
      </div>
    </div>
  {/if}
  {#if !narrow.current || isOpen}
    <aside bind:this={panel}>
      {#if narrow.current}
        <button class="back" onclick={() => desk.choose(null)}>
          <Icon name="back" /><span>{w.devices.back}</span>
        </button>
      {/if}
      {#if desk.adding?.what === "usb"}
        <!-- Each port starts afresh. -->
        {#key desk.adding.port?.name}<AddUsb {desk} port={desk.adding.port} />{/key}
      {:else if desk.adding}
        <AddWired {desk} />
      {:else if chosen === "pi"}
        <PiPanel {desk} />
      {:else if chosen && item}
        {#key `${chosen.side} ${chosen.name}`}
          {#if chosen.side === "inputs" && !isDevice(item)}
            <ControlPanel {desk} name={chosen.name} input={item} />
          {:else}
            <DevicePanel {desk} side={chosen.side} name={chosen.name} device={item} />
          {/if}
        {/key}
      {:else}
        <p>{desk.locked ? w.devices.hintLocked : w.devices.hint}</p>
      {/if}
      <FileText {draft} />
    </aside>
  {/if}
</main>

<style>
  main {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 420px;
    align-items: start;
  }

  .list {
    padding: 20px 28px 28px;
  }

  .list > :global(*) {
    margin: 0 0 14px;
  }

  .note {
    padding: 14px 18px;
    border-radius: 8px;
    background: var(--tint);
  }

  .note p {
    margin: 2px 0 10px;
  }

  .fresh {
    padding: 8px 18px;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 24px;
    border: 1px dashed var(--ink);
    border-radius: 8px;
  }

  .fresh > b {
    font-weight: 400;
  }

  .one {
    display: flex;
    align-items: center;
    gap: 10px;
    font-weight: 600;
  }

  .sides {
    display: grid;
    grid-template-columns: minmax(0, 1.65fr) minmax(0, 1fr);
    gap: 14px 24px;
    max-width: 1300px;
  }

  .sides > section {
    display: grid;
    align-content: start;
    gap: 14px;
  }

  h1 {
    margin: 0;
    font-size: 18px;
    line-height: 1.3;
  }

  aside {
    position: sticky;
    top: 0;
    min-height: calc(100vh - 68px);
    max-height: 100vh;
    padding: 20px 28px 28px;
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    align-content: start;
    gap: 22px;
    overflow-y: auto;
    background: var(--side);
  }

  .back {
    min-height: 44px;
    padding: 0;
    display: flex;
    align-items: center;
    gap: 4px;
    border: 0;
    background: transparent;
    text-decoration: underline;
    text-underline-offset: 3px;
  }

  .lock {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .card > .quiet {
    margin: 0 18px;
  }

  /* What the cards and the panels share. */
  main :global {
    .card {
      padding-bottom: 4px;
      border-radius: 8px;
      background: var(--card);
      box-shadow: 0 1px 2px rgb(0 0 0 / 22%);
    }

    /* An output has nothing under its name. */
    .card:has(> .bar:only-child) {
      padding-bottom: 0;

      .bar {
        border-radius: 8px;
      }
    }

    .card.chosen {
      box-shadow: 0 0 0 3px var(--ink);
    }

    .bar {
      width: 100%;
      min-height: 46px;
      padding: 0 18px;
      display: flex;
      align-items: center;
      gap: 10px;
      border: 0;
      border-radius: 8px 8px 0 0;
      background: var(--bar);
      color: var(--on-bar);
      text-align: left;
    }

    .bar.bad {
      background: var(--card-track);
      color: var(--ink);
    }

    .bar b {
      font-size: 18px;
      overflow-wrap: anywhere;
    }

    .bar:not(.bad) > span {
      color: var(--bar-2);
    }

    .bar > span:last-child {
      margin-left: auto;
    }

    .dashed {
      width: 100%;
      min-height: 48px;
      border: 1px dashed var(--ink);
      border-radius: 8px;
      background: transparent;
    }

    aside {
      h2 {
        margin: 0;
        display: flex;
        align-items: center;
        gap: 10px;
        font-size: 21px;
        line-height: 1.2;
        overflow-wrap: anywhere;
      }

      h3 {
        margin: 0 0 6px;
        font-size: 16px;
        font-weight: 600;
        line-height: 1.3;
      }

      p {
        margin: 4px 0 0;
      }
    }
  }

  @media (max-width: 1079px) {
    main {
      display: block;
    }

    aside {
      position: static;
      max-width: 620px;
      margin: 0 auto;
      max-height: none;
      padding-top: 10px;
    }

    main.open {
      background: var(--side);
    }
  }

  @media (max-width: 600px) {
    .list {
      padding: 14px 16px 20px;
    }

    .sides {
      display: grid;
      grid-template-columns: minmax(0, 1fr);
    }

    aside {
      padding: 8px 16px 24px;
    }

    .fresh {
      padding: 8px 14px;
    }

    .one {
      flex: 1;
    }

    .one button {
      margin-left: auto;
    }
  }
</style>
