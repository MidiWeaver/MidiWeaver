<script lang="ts">
  import { untrack } from "svelte";
  import { MediaQuery } from "svelte/reactivity";
  import Devices from "./Devices.svelte";
  import Icon from "./Icon.svelte";
  import Outputs from "./Outputs.svelte";
  import Problems from "./Problems.svelte";
  import Routes from "./Routes.svelte";
  import { hashOf } from "./lib/bench.svelte";
  import { Choice } from "./lib/choice.svelte";
  import type { Config } from "./lib/config";
  import type { Link } from "./lib/link.svelte";
  import { preferences } from "./lib/prefs.svelte";
  import { type Cable, sceneText, studio } from "./lib/studio";

  const { link, config }: { link: Link; config: Config } = $props();
  const w = $derived(preferences.words);
  /** Too narrow for the cables: a list instead. The styles use it too. */
  const narrow = new MediaQuery("max-width: 1079px");

  const setup = $derived(config.files["setup.toml"]);
  const scenes = $derived(Object.keys(setup.scenes ?? {}));
  const playing = $derived(link.live?.scene ?? null);
  /** `undefined` until someone chooses: then, the one that plays. */
  let looked = $state<string | null | undefined>(undefined);
  const view = $derived.by(() => {
    if (looked === null || (looked !== undefined && scenes.includes(looked))) return looked;
    const first = playing ?? setup.start;
    return first !== undefined && scenes.includes(first) ? first : null;
  });

  const drawn = $derived(studio(config, view, w));
  const choice = new Choice(
    () => drawn,
    () => narrow.current,
  );
  /** The patch of the route that is chosen, if there is a file to change. */
  const patch = $derived.by(() => {
    const route = drawn.routes.find(({ id }) => id === choice.chosen);
    return route && config.patches[route.name]?.system === false ? route.name : null;
  });
  const about = $derived(sceneText(config, view, w).join(" "));

  function look(scene: string | null) {
    // Whoever looks at the scene that plays follows it.
    looked = scene === playing && scene !== null ? undefined : scene;
    choice.clear();
  }

  $effect(() => {
    void view;
    void config;
    // What was chosen may not be there any more.
    untrack(() => choice.clear());
  });

  let desk: HTMLElement | undefined = $state();
  let plugs = $state.raw(new Map<string, [number, number]>());

  function measure() {
    if (!desk) return;
    const { left, top } = desk.getBoundingClientRect();
    const found = [...desk.querySelectorAll<HTMLElement>("[data-plug]")].map((plug) => {
      const box = plug.getBoundingClientRect();
      const [x, y] = [box.left + box.width / 2 - left, box.top + box.height / 2 - top];
      return [plug.dataset.plug ?? "", [x, y]] as [string, [number, number]];
    });
    plugs = new Map(found);
  }

  $effect(() => {
    // After the boxes have changed, and each time that they take another size.
    void drawn;
    if (!desk || narrow.current) return;
    measure();
    const watch = new ResizeObserver(measure);
    for (const column of desk.querySelectorAll(".column")) watch.observe(column);
    return () => watch.disconnect();
  });

  function path(cable: Cable): string {
    const [from, to] = [plugs.get(cable.from), plugs.get(cable.to)];
    if (!from || !to) return "";
    const middle = (from[0] + to[0]) / 2;
    return `M${from[0]} ${from[1]}C${middle} ${from[1]} ${middle} ${to[1]} ${to[0]} ${to[1]}`;
  }
  const kinds = ["midi", "note", "unipolar", "bipolar", "on_off", "selector"] as const;
</script>

<main id="setup">
  <div class="top">
    <div class="tabs" role="group" aria-label={w.scenes}>
      {#if scenes.length}
        <button aria-pressed={view === null} onclick={() => look(null)}>{w.everyScene}</button>
      {/if}
      {#each scenes as scene (scene)}
        <button aria-pressed={view === scene} onclick={() => look(scene)}>
          {#if scene === playing}
            <svg role="img" aria-label={w.playing} width="11" height="12" viewBox="0 0 11 12">
              <path d="M0 0L11 6L0 12Z" fill="currentColor" />
            </svg>
          {/if}
          {scene}
        </button>
      {/each}
    </div>
    {#if scenes.length}<p>{about}</p>{/if}
    <div class="actions">
      {#if patch !== null}<a class="plain" href={hashOf(patch)}>{w.patch.edit}</a>{/if}
      {#if choice.chosen !== null}
        <button class="plain" onclick={() => choice.clear()}>{w.showAll}</button>
      {/if}
      {#if link.live && view !== null && view !== playing}
        <button class="plain strong" onclick={() => link.changeScene(view)}>
          {w.switchTo(view)}
        </button>
      {/if}
    </div>
  </div>
  {#if narrow.current && choice.chosen === null}<p class="tap">{w.tap}</p>{/if}

  <div class="desk" bind:this={desk}>
    {#if !narrow.current}
      <svg class="cables" aria-hidden="true">
        {#each drawn.cables as cable (`${cable.start} ${cable.end}`)}
          <path class={{ dim: !(choice.shows(cable.start) && choice.shows(cable.end)) }}
            d={path(cable)}
            stroke="var(--{cable.kind})"
          />
        {/each}
      </svg>
    {/if}
    <section class="column" aria-label={w.inputs}>
      <Devices {config} studio={drawn} {choice} {link} />
    </section>
    <section class="column" aria-label={w.patches}><Routes studio={drawn} {choice} /></section>
    <section class="column" aria-label={w.outputs}><Outputs studio={drawn} {choice} {link} /></section>
  </div>

  <ul class="legend">
    {#if !narrow.current}
      {#each kinds as kind (kind)}
        <li><span class="line" style:background="var(--{kind})"></span>{w.types[kind]}</li>
      {/each}
      <li>{w.squarePlug}</li>
    {/if}
    <li><Icon name="funnel" size={18} />{w.filteredLegend}</li>
    <li><Icon name="nofunnel" size={18} color="var(--tech)" />{w.sharedLegend}</li>
  </ul>
</main>
{#if config.warnings.length}<Problems title={w.warnings} problems={config.warnings} />{/if}

<style>
  main {
    padding: 20px 28px 28px;
  }

  .top,
  .tabs,
  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }

  .tabs button {
    min-height: 44px;
    padding: 0 18px;
    display: flex;
    align-items: center;
    gap: 8px;
    border: 0;
    border-radius: 6px;
    background: var(--card);
    font-weight: 600;
  }

  .tabs button[aria-pressed="true"] {
    background: var(--ink);
    color: var(--on-ink);
  }

  .top p {
    margin: 0;
    padding: 0 12px;
  }

  .actions {
    margin-left: auto;
    /* Nothing moves when the buttons come. */
    min-height: 44px;
  }

  .actions a {
    display: flex;
    align-items: center;
    color: inherit;
    text-decoration: none;
  }

  .strong {
    font-weight: 600;
  }

  .desk {
    position: relative;
    margin-top: 18px;
    display: grid;
    grid-template-columns: minmax(300px, 340px) minmax(280px, 340px) minmax(310px, 360px);
    justify-content: space-between;
    align-items: start;
    column-gap: 60px;
    max-width: 1500px;
  }

  .column {
    display: grid;
    gap: 20px;
    position: relative;
    min-width: 0;
  }

  .cables {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    overflow: visible;
    pointer-events: none;
    fill: none;
    stroke-width: 4;
  }

  .cables path {
    transition: opacity 0.12s;
  }

  .cables .dim {
    opacity: 0.1;
  }

  .legend {
    list-style: none;
    margin: 24px 0 0;
    padding: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 8px 24px;
    font-size: 15px;
  }

  .legend li {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .line {
    width: 38px;
    height: 4px;
  }

  .tap {
    margin: 14px 0 0;
  }

  /* What the three columns share. */
  .desk :global {
    .card {
      position: relative;
      padding-bottom: 8px;
      border-radius: 8px;
      background: var(--card);
      box-shadow: 0 1px 2px rgb(0 0 0 / 22%);
      transition: opacity 0.12s;
    }

    .card.chosen:not(.dim) {
      box-shadow: 0 0 0 2px var(--ink);
    }

    .card.dim,
    .card:not(.dim) .dim {
      opacity: 0.3;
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

    .bar b {
      flex: 1;
      font-size: 18px;
      overflow-wrap: anywhere;
    }

    .bar span {
      color: var(--bar-2);
    }

    .bar.away {
      background: var(--card-track);
      color: var(--ink);
    }

    .bar.away span {
      color: var(--bad);
      font-weight: 600;
    }

    .row {
      position: relative;
      transition: opacity 0.12s;
    }

    .row button {
      width: 100%;
      min-height: 44px;
      padding: 2px 18px;
      display: flex;
      align-items: center;
      gap: 10px;
      border: 0;
      background: transparent;
      text-align: left;
      line-height: 1.2;
    }

    .row button.pointed,
    .row button[aria-pressed="true"] {
      background: var(--tint);
    }

    .row .text {
      margin-left: auto;
      font-size: 15px;
      color: var(--ink-2);
      text-align: right;
    }

    .row button > b {
      overflow-wrap: anywhere;
    }
  }

  @media (max-width: 1079px) {
    .desk {
      display: grid;
      grid-template-columns: repeat(auto-fit, minmax(min(100%, 320px), 1fr));
      column-gap: 20px;
      row-gap: 20px;
    }

    /* Only what is linked to what has been chosen. */
    .desk :global .dim {
      display: none;
    }
  }

  @media (max-width: 600px) {
    main {
      padding: 12px 16px 20px;
    }

    .top p {
      padding: 0;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .cables path,
    .desk :global(*) {
      transition: none;
    }
  }
</style>
