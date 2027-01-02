<script lang="ts">
  import { untrack } from "svelte";
  import Devices from "./Devices.svelte";
  import DraftNotes from "./DraftNotes.svelte";
  import Icon from "./Icon.svelte";
  import Outputs from "./Outputs.svelte";
  import Problems from "./Problems.svelte";
  import Routes from "./Routes.svelte";
  import FileText from "./devices/FileText.svelte";
  import type { Board } from "./lib/board.svelte";
  import type { Config } from "./lib/config";
  import type { Side } from "./lib/doc";
  import { preferences } from "./lib/prefs.svelte";
  import { type Cable, type Studio, sceneText } from "./lib/studio";
  import NewScene from "./setup/NewScene.svelte";
  import ScenePanel from "./setup/ScenePanel.svelte";

  /** `config` and `drawn` are those of the draft. */
  interface Props {
    board: Board;
    config: Config;
    drawn: Studio;
  }
  const { board, config, drawn }: Props = $props();
  const w = $derived(preferences.words);
  const b = $derived(w.board);
  const { choice, scenes, view, playing, source } = $derived(board);
  const { link, draft } = $derived(board.desk);
  /** The engine only knows the scenes that have been applied. */
  const isApplied = $derived(
    view !== null && link.config?.files["setup.toml"].scenes?.[view] !== undefined,
  );
  const about = $derived(sceneText(config, view, w).join(" "));
  let isNaming = $state(false);

  /** What the chosen control or device is, to set it up in its own page. */
  const item = $derived.by(() => {
    const id = choice.chosen ?? "";
    const name = id.slice(2);
    const side: Side | null = id.startsWith("s:") ? "inputs" : id.startsWith("x:") ? "outputs" : null;
    return side && board.desk.hardware[side]?.[name] ? { side, name } : null;
  });
  /** What can be linked from the chosen one. */
  const start = $derived.by(() => {
    const id = choice.chosen ?? "";
    return id.startsWith("s:") && config.inputs[id.slice(2)] ? board.control({ id }) : null;
  });
  function setUp() {
    if (item) board.desk.choose(item);
    location.hash = "#devices";
  }

  function look(scene: string | null) {
    board.look(scene);
    isNaming = false;
  }

  $effect(() => {
    void link.config;
    // Once applied, the scenes may be in another order.
    untrack(() => board.rest());
  });
  $effect(() => {
    // What was chosen may not be there any more.
    const id = choice.chosen;
    if (id === null || drawn.boxes.has(id)) return;
    const [kind, name = ""] = [id.slice(0, 2), id.slice(2)];
    const isThere =
      kind === "s:"
        ? name in config.inputs
        : kind === "m:"
          ? drawn.routes.some((route) => route.id === id)
          : kind === "x:"
            ? drawn.outputs.some((output) => output.id === id)
            : drawn.next.has(id) || drawn.previous.has(id);
    if (!isThere) untrack(() => choice.clear());
  });

  type Point = [number, number];

  let desk = $state<HTMLElement>();
  let plugs = $state.raw(new Map<string, Point>());

  function measure() {
    if (!desk) return;
    const { left, top } = desk.getBoundingClientRect();
    const found = [...desk.querySelectorAll<HTMLElement>("[data-plug]")].map((plug) => {
      const box = plug.getBoundingClientRect();
      const [x, y] = [box.left + box.width / 2 - left, box.top + box.height / 2 - top];
      return [plug.dataset.plug ?? "", [x, y]] as [string, Point];
    });
    plugs = new Map(found);
  }

  $effect(() => {
    // After the boxes have changed, and each time that they take another size.
    void drawn;
    void board.source;
    void board.choosing;
    if (!desk || board.narrow) return;
    measure();
    const watch = new ResizeObserver(measure);
    for (const column of desk.querySelectorAll(".column")) watch.observe(column);
    return () => watch.disconnect();
  });

  const path = (cable: Cable) => curve(plugs.get(cable.from), plugs.get(cable.to));
  function curve(from: Point | undefined, to: Point | undefined): string {
    if (!from || !to) return "";
    const middle = (from[0] + to[0]) / 2;
    return `M${from[0]} ${from[1]}C${middle} ${from[1]} ${middle} ${to[1]} ${to[0]} ${to[1]}`;
  }
  /** The end that follows the finger. */
  const loose = $derived.by(() => {
    if (!source || !board.loose || !desk) return "";
    const { left, top } = desk.getBoundingClientRect();
    const [x, y] = board.loose;
    const [from, to]: (Point | undefined)[] = [plugs.get(source.id), [x - left, y - top]];
    return source.what === "in" ? curve(to, from) : curve(from, to);
  });
  const middle = $derived.by(() => {
    const [from, to] = [plugs.get(board.cable?.from ?? ""), plugs.get(board.cable?.to ?? "")];
    return from && to ? { x: (from[0] + to[0]) / 2, y: (from[1] + to[1]) / 2 } : null;
  });
  /** The two ends of the link that has been clicked, in words. */
  const ends = $derived.by((): [string, string] => {
    const { from = "", to = "" } = board.cable ?? {};
    const route = (id: string) => {
      const [number, plug] = id.slice(2).split("|");
      const name = drawn.routes.find((route) => route.id === `m:${number}`)?.name ?? "";
      return `${name} ${plug}`;
    };
    return from.startsWith("s:")
      ? [from.slice(2), route(to)]
      : [route(from), to.slice(2).split("|")[0] ?? ""];
  });
  const kinds = ["midi", "note", "unipolar", "bipolar", "on_off", "selector"] as const;
</script>

<svelte:window
  onkeydown={(event) => {
    if (event.key === "Escape" && (board.isBusy || board.cable)) board.stop();
  }}
/>
<main id="setup">
  <DraftNotes {draft} quiet={board.desk.holes > 0} />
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
      <button class="new" aria-expanded={isNaming} onclick={() => (isNaming = !isNaming)}>
        {b.newScene}
      </button>
    </div>
    {#if scenes.length}
      <p>
        {about}
        {#if view !== null}
          <button
            class="quiet"
            aria-expanded={board.isOpen}
            onclick={() => (board.isOpen = !board.isOpen)}
          >
            {board.isOpen ? w.close : b.sceneSettings(view)}
          </button>
        {/if}
      </p>
    {/if}
    <div class="actions">
      {#if source}
        <span role="status">
          {source.what === "in" ? b.whatInto(source.name) : b.whereTo(source.name)}
        </span>
        <button class="plain" onclick={() => board.stop()}>{b.stop}</button>
      {:else}
        {#if start}
          <button class="plain" onclick={() => board.link(start)}>{b.linkOf(start.name)}</button>
        {/if}
        {#if item}
          <button class="plain" onclick={setUp}>{b.setUp(item.name)}</button>
        {/if}
        {#if choice.chosen !== null}
          <button class="plain" onclick={() => board.rest()}>{w.showAll}</button>
        {/if}
      {/if}
      {#if link.live && view !== null && view !== playing && isApplied}
        <button class="plain strong" onclick={() => link.changeScene(view)}>
          {w.switchTo(view)}
        </button>
      {/if}
      {#if !board.isBusy}
        <button
          class="plain log"
          aria-pressed={board.desk.log.isOpen}
          title={w.log.open}
          onclick={() => (board.desk.log.isOpen ? board.desk.log.close() : board.desk.log.open())}
        >
          <Icon name="list" size={20} />{w.log.title}
        </button>
        <button class="main live" disabled={!link.online} onclick={() => link.setStage(true)}>
          <Icon name="lock" size={20} />{w.stage.go}
        </button>
      {/if}
    </div>
  </div>
  {#if isNaming}
    <NewScene {board} onclose={() => (isNaming = false)} />
  {:else if board.isOpen && view !== null}
    {#key view}<ScenePanel {board} scene={view} />{/key}
  {/if}
  {#if board.narrow && choice.chosen === null && !board.isBusy}<p class="tap">{w.tap}</p>{/if}

  <div class="desk" bind:this={desk}>
    {#if !board.narrow}
      <svg class="cables" aria-hidden="true">
        {#each drawn.cables as cable (`${cable.start} ${cable.end}`)}
          <path
            class={{
              cable: true,
              dim: !(choice.shows(cable.start) && choice.shows(cable.end)),
              picked: board.cable?.start === cable.start && board.cable.end === cable.end,
            }}
            d={path(cable)}
            stroke="var(--{cable.kind})"
          />
          {#if !board.isBusy}
            <!-- The links of a route can also be removed with the keyboard, once it is chosen. -->
            <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
            <path
              class="wide"
              data-cable="{cable.start} {cable.end}"
              d={path(cable)}
              onclick={() => {
                board.rest();
                board.cable = cable;
              }}
            />
          {/if}
        {/each}
        {#if loose}<path class="loose" d={loose} />{/if}
      </svg>
    {/if}
    <section class="column" aria-label={w.inputs}>
      <Devices {board} {config} studio={drawn} />
    </section>
    <section class="column" aria-label={w.patches}><Routes {board} /></section>
    <section class="column" aria-label={w.outputs}><Outputs {board} studio={drawn} /></section>
    {#if middle && board.cable}
      <div class="cut" role="group" style:left="{middle.x}px" style:top="{middle.y}px">
        <span>{b.cable(...ends)}</span>
        <button class="danger" onclick={() => board.cut()}>{b.unlink}</button>
        <button class="plain" onclick={() => (board.cable = null)}>{w.close}</button>
      </div>
    {/if}
  </div>

  <ul class="legend">
    {#if !board.narrow}
      {#each kinds as kind (kind)}
        <li><span class="line" style:background="var(--{kind})"></span>{w.types[kind]}</li>
      {/each}
      <li>{w.squarePlug}</li>
    {/if}
    <li><Icon name="funnel" size={18} />{w.filteredLegend}</li>
    <li><Icon name="nofunnel" size={18} color="var(--tech)" />{w.sharedLegend}</li>
  </ul>
  <FileText {draft} file="setup.toml" />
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

  .tabs .new {
    border: 1px dashed var(--ink);
    background: transparent;
    font-weight: 400;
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
    flex: 1 1 260px;
    margin: 0;
    padding: 0 12px;
    line-height: 1.3;
  }

  .top p .quiet {
    min-height: 0;
    padding: 4px 0;
  }

  .actions {
    margin-left: auto;
    /* Nothing moves when the buttons come. */
    min-height: 44px;
  }

  .actions span {
    font-weight: 600;
  }

  .live,
  .log {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .strong {
    font-weight: 600;
  }

  .log[aria-pressed="true"] {
    background: var(--ink);
    color: var(--on-ink);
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

  .cables .wide {
    stroke: transparent;
    stroke-width: 18;
    pointer-events: stroke;
    cursor: pointer;
  }

  .cables .picked {
    stroke-width: 7;
  }

  .cables .loose {
    stroke: var(--ink);
    stroke-dasharray: 10 7;
  }

  .cut {
    position: absolute;
    z-index: 3;
    width: max-content;
    max-width: 300px;
    padding: 10px 14px 14px;
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    border-radius: 8px;
    background: var(--card);
    box-shadow:
      0 0 0 2px var(--ink),
      0 6px 18px rgb(0 0 0 / 30%);
    transform: translate(-50%, -50%);
  }

  .cut span {
    width: 100%;
    font-weight: 600;
    overflow-wrap: anywhere;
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

    /* For the button of its log. */
    .bar:has(+ .log) {
      padding-right: 50px;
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

    /* Where the link can go. */
    .aim {
      border: 0;
      background: var(--tint);
      box-shadow: inset 0 0 0 2px var(--ink);
    }

    .bar.aim {
      background: var(--tint);
      color: var(--ink);

      span {
        font-weight: 600;
        color: inherit;
      }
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
