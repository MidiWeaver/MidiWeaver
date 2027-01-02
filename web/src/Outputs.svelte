<script lang="ts">
  import Icon from "./Icon.svelte";
  import Plug from "./Plug.svelte";
  import LogOpen from "./log/Open.svelte";
  import type { Board } from "./lib/board.svelte";
  import { busy } from "./lib/load";
  import { preferences } from "./lib/prefs.svelte";
  import type { Studio } from "./lib/studio";

  const { board, studio }: { board: Board; studio: Studio } = $props();
  const { choice, targets } = $derived(board);
  const { link } = $derived(board.desk);
  const w = $derived(preferences.words);

  const traffic = (name: string) => {
    const measured = link.load?.outputs?.[name];
    return measured && link.live ? busy(name, measured, w) : null;
  };
</script>

{#each studio.outputs as output (output.id)}
  {const away = $derived(link.engine?.devices?.[`output ${output.name}`] === null)}
  {const now = $derived(traffic(output.name))}
  {const target = $derived(targets.get(output.id))}
  <section
    class={["card", { dim: !choice.opens(output.id), chosen: choice.lit }]}
    data-target={target ? output.id : undefined}
  >
    <button class={["bar", { away, aim: target }]} {...choice.of(output.id)}>
      <Icon name={output.icon} />
      <b>{output.name}</b>
      <span>{target ? target.how : away ? w.away : output.port}</span>
    </button>
    <LogOpen log={board.desk.log} device={`output ${output.name}`} name={output.name} />
    {#if now && !away}
      <p class="traffic">
        {#if now.share !== null}
          <span class="track">
            <span class={{ late: now.late }} style:width="{now.share}%"></span>
          </span>
          {w.ofCable(w.percent(now.share))}
        {/if}
        <b class={{ late: now.late }}>{now.text}</b>
      </p>
    {/if}
    {#each output.channels as channel (channel.title)}
      <h3 class={{ dim: !channel.rows.some((row) => choice.shows(row.id)) }}>{channel.title}</h3>
      {#each channel.rows as row (row.id)}
        <div class={["row", { dim: !choice.shows(row.id) }]}>
          <button class={{ pointed: choice.pointed === row.id }} {...choice.of(row.id)}>
            <b>
              {#if row.code}<code>{row.code}</code>{/if}
              {row.name}
            </b>
            <span class="text">{row.text}</span>
          </button>
          <Plug id={row.id} kind={row.id.includes("|note|") ? "note" : "midi"} />
        </div>
        {#if row.clash}<p class={["clash", { dim: !choice.shows(row.id) }]}>{w.clash}</p>{/if}
      {/each}
    {:else}
      <p class="none">{w.receivesNothing}</p>
    {/each}
  </section>
{/each}

<style>
  h3 {
    margin: 0;
    padding: 10px 18px 0;
    font-size: 14px;
    line-height: 20px;
    font-weight: 600;
    color: var(--ink-2);
  }

  code {
    font-weight: 600;
  }

  p {
    margin: 0;
    padding: 0 18px;
  }

  .none {
    padding: 10px 18px 2px;
    color: var(--ink-2);
  }

  .clash {
    padding-bottom: 6px;
    font-size: 14px;
    line-height: 18px;
    font-weight: 500;
    color: var(--bad);
  }

  .traffic {
    padding-top: 10px;
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 14px;
    line-height: 20px;
    color: var(--ink-2);
    font-variant-numeric: tabular-nums;
  }

  .traffic b {
    margin-left: auto;
  }

  .track {
    width: 96px;
    height: 6px;
    border-radius: 3px;
    background: var(--card-track);
    overflow: hidden;
  }

  .track span {
    display: block;
    height: 100%;
    background: var(--ink);
  }

  .track .late {
    background: var(--bad);
  }

  b.late {
    color: var(--bad);
  }
</style>
