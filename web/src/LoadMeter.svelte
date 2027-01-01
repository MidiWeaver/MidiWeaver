<script lang="ts">
  import type { Config, Load } from "./lib/config";
  import { busy, processor, worst } from "./lib/load";
  import { preferences } from "./lib/prefs.svelte";

  const { load, config }: { load: Load; config: Config | null } = $props();
  const w = $derived(preferences.words);
  const cpu = $derived(processor(load, w));
  const first = $derived(worst(load, w));
  const outputs = $derived(
    Object.entries(load.outputs ?? {}).map(([name, traffic]) => busy(name, traffic, w)),
  );
  let open = $state(false);
  let whole: HTMLElement;

  const port = (name: string) => {
    const output = config?.files["hardware.toml"].outputs?.[name];
    return output?.type === "midi_din" ? "DIN" : (output?.device ?? "");
  };
</script>

<svelte:window
  onkeydown={(event) => event.key === "Escape" && (open = false)}
  onpointerdown={(event) => !whole.contains(event.target as Node) && (open = false)}
/>

{#snippet parts(height: number)}
  <span class="track" style:height="{height}px">
    {#each cpu?.parts ?? [] as part (part.name)}
      <span style:width="{part.share}%" style:background={part.color}></span>
    {/each}
  </span>
{/snippet}

{#snippet cable(share: number, late: boolean)}
  <span class="track"><span class={{ late }} style:width="{share}%"></span></span>
{/snippet}

<div class="load" bind:this={whole}>
  <button onclick={() => (open = !open)} aria-expanded={open} title={w.load}>
    {#if cpu}
      <span class="cpu"><i>CPU</i>{@render parts(8)}<b>{cpu.total}</b></span>
    {/if}
    {#if first}
      <span class="outputs">
        <i>{w.outputs}</i>
        {#if first.share !== null}{@render cable(first.share, first.late)}{/if}
        <b class={{ late: first.late }}>{first.late ? `${first.name}: ` : ""}{first.text}</b>
      </span>
    {/if}
  </button>
  {#if open}
    <div class="more">
      {#if cpu}
        <p><b>CPU</b><b>{cpu.total}</b></p>
        {@render parts(12)}
        <ul>
          {#each cpu.parts as part (part.name)}
            <li>
              <span class="mark" style:background={part.color}></span>
              <span class="name">{part.name}<i>{part.more}</i></span>
              <span class="number">{part.text}</span>
            </li>
          {/each}
        </ul>
      {/if}
      {#if outputs.length}
        <p class="line"><b>{w.outputs}</b></p>
        {#each outputs as output (output.name)}
          <p>
            <span>{output.name} <i>{port(output.name)}</i></span>
            <span class={{ late: output.late }}>{output.text}</span>
          </p>
          {#if output.share !== null}
            <p class="cable">
              {@render cable(output.share, output.late)}
              <i>{w.ofCable(w.percent(output.share))}</i>
            </p>
          {/if}
        {/each}
        {#if outputs.some(({ late }) => late)}<p>{w.lateHelp}</p>{/if}
      {/if}
    </div>
  {/if}
</div>

<style>
  .load {
    position: relative;
    font-size: 15px;
  }

  button {
    min-height: 44px;
    padding: 0 12px;
    display: flex;
    align-items: center;
    gap: 20px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    white-space: nowrap;
  }

  button > span {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  i {
    font-style: normal;
    color: var(--bar-2);
  }

  b,
  .number {
    font-variant-numeric: tabular-nums;
  }

  .track {
    flex: 1 1 auto;
    height: 8px;
    display: flex;
    gap: 2px;
    border-radius: 6px;
    background: var(--track);
    overflow: hidden;
  }

  .track span {
    flex: none;
    min-width: 2px;
    background: var(--on-bar);
  }

  .cpu .track {
    width: 88px;
  }

  .outputs .track {
    width: 56px;
  }

  .late {
    color: var(--bar-bad);
  }

  .track span.late {
    background: var(--bar-bad);
  }

  .more {
    position: absolute;
    z-index: 5;
    right: 0;
    top: 56px;
    width: 380px;
    padding: 16px 18px 18px;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--bar);
    box-shadow: 0 6px 24px rgb(0 0 0 / 35%);
  }

  p {
    margin: 8px 0 0;
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 10px;
    line-height: 1.35;
  }

  p:first-child {
    margin: 0 0 8px;
  }

  .cable {
    margin-top: 4px;
  }

  .line {
    margin-top: 14px;
    padding-top: 12px;
    border-top: 1px solid var(--line);
  }

  ul {
    list-style: none;
    margin: 10px 0 0;
    padding: 0;
  }

  li {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-top: 4px;
  }

  .mark {
    width: 12px;
    height: 12px;
    border-radius: 3px;
  }

  .name {
    flex: 1;
  }

  @media (min-width: 601px) and (max-width: 1500px) {
    button {
      padding: 0 4px;
      gap: 14px;
    }

    .cpu .track {
      width: 50px;
    }

    .outputs .track {
      width: 40px;
    }
  }

  /* The numbers are enough. */
  @media (min-width: 601px) and (max-width: 1250px) {
    button .track {
      display: none;
    }
  }

  @media (max-width: 600px) {
    /* A line of its own, under the others. */
    .load {
      order: 1;
      flex: 1 0 100%;
      min-width: 0;
      margin: 0 -16px -10px;
      border-top: 1px solid var(--track);
    }

    button {
      width: 100%;
      padding: 0 16px;
      justify-content: space-between;
      gap: 10px;
      border-radius: 0;
    }

    .cpu .track {
      width: 40px;
    }

    .outputs .track {
      width: 30px;
    }

    .outputs {
      min-width: 0;
    }

    .outputs b {
      overflow: hidden;
      text-overflow: ellipsis;
    }

    .more {
      position: static;
      width: auto;
      border: 0;
      box-shadow: none;
      padding: 12px 16px 18px;
    }
  }
</style>
