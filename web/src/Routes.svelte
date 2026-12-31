<script lang="ts">
  import Plug from "./Plug.svelte";
  import type { Board } from "./lib/board.svelte";
  import { preferences } from "./lib/prefs.svelte";
  import type { Route, Socket } from "./lib/studio";
  import { followed } from "./lib/doc";
  import { paramsOf } from "./lib/routes";
  import Chooser from "./setup/Chooser.svelte";
  import RouteEditor from "./setup/RouteEditor.svelte";

  const { board }: { board: Board } = $props();
  const { choice, targets } = $derived(board);
  const routes = $derived(board.studio?.routes ?? []);
  const w = $derived(preferences.words);

  /** With the parameters that a link could move, while someone makes one. */
  function inputs(route: Route): Socket[] {
    const params = Object.entries(paramsOf(board.desk.draft.doc, route.use));
    const more = params.flatMap(([name, param]): Socket[] => {
      const [id, kind] = [`p:${route.id.slice(2)}|${name}`, followed(param)];
      const isShown = route.inputs.some((socket) => socket.id === id);
      return kind && targets.has(id) && !isShown ? [{ id, name, kind, parameter: true, to: [] }] : [];
    });
    return [...route.inputs, ...more];
  }
  const into = (socket: Socket) => (socket.parameter ? "params" : "inputs");
</script>

{#each routes as route (route.id)}
  {const [only, ...others] = $derived(route.outputs)}
  {const isChosen = $derived(choice.chosen === route.id && !board.isBusy)}
  <div class={["card route", { dim: !choice.opens(route.id), chosen: choice.lit }]}>
    <button class="whole" {...choice.of(route.id)}>
      <span class="title">
        <b>
          {#if route.makes}
            <svg aria-hidden="true" width="11" height="14" viewBox="0 0 11 14">
              <path d="M1 2L9.5 7L1 12Z" />
            </svg>
          {/if}{route.name}
        </b>
        {#if route.file}<span class="file">{route.file}</span>{/if}
        {#if route.always}<span class="badge">{w.everyBadge}</span>{/if}
      </span>
      <span class="about">
        {#if route.code}<code>{route.code}</code>{/if}
        {route.text}
      </span>
      {#if route.settings}<span class="about">{route.settings}</span>{/if}
    </button>
    <div class="sockets">
      <div>
        {#each inputs(route) as socket (socket.id)}
          {const target = $derived(targets.get(socket.id))}
          {const missing = $derived(!socket.to.length && board.needs(route, socket.name))}
          <svelte:element
            this={target ? "button" : "span"}
            class={["socket", { aim: target, missing, dim: !choice.shows(socket.id) }]}
            style:--color="var(--{socket.kind})"
            data-target={target ? socket.id : undefined}
            onclick={target?.go}
            role={target ? "button" : undefined}
          >
            <Plug
              id={socket.id}
              kind={socket.kind}
              square={socket.parameter}
              ondrag={(event) =>
                board.drag(
                  {
                    what: "in",
                    id: socket.id,
                    name: socket.name,
                    place: route.place,
                    into: into(socket),
                    kind: socket.kind,
                  },
                  event,
                )}
            />
            {socket.parameter ? w.sets(socket.name) : socket.name}
            {#if target}<span class="how">{target.how}</span>
            {:else if missing}<span class="how">{w.board.toLink}</span>
            {:else if socket.to.length}<span class="link">← {w.and(socket.to)}</span>{/if}
          </svelte:element>
        {/each}
      </div>
      {#if others.length}
        <div>
          {#each route.outputs as socket (socket.id)}
            <span class="socket out">
              {socket.name}
              {#if socket.to.length}<span class="link">→ {w.and(socket.to)}</span>{/if}
              {@render leaves(route, socket)}
            </span>
          {/each}
        </div>
      {/if}
    </div>
    {#if only && !others.length}
      <span class="only">{@render leaves(route, only)}</span>
      {#if only.to.length}<span class="link to">→ {w.and(only.to)}</span>{/if}
    {/if}
    {#if isChosen}<RouteEditor {board} {route} />{/if}
  </div>
{/each}
{#if board.choosing}
  <Chooser {board} choosing={board.choosing} />
{:else if targets.has("new")}
  <button class="aim through" data-target="new" onclick={targets.get("new")?.go}>
    {w.board.goThrough}
  </button>
{:else if !board.source}
  <button class="add" onclick={() => board.askPatch()}>{w.board.addPatch}</button>
{/if}

{#snippet leaves(route: Route, socket: Socket)}
  <Plug
    id={socket.id}
    kind={socket.kind}
    right
    ondrag={(event) =>
      board.drag({ what: "out", id: socket.id, name: socket.name, place: route.place }, event)}
  />
{/snippet}

<style>
  .route {
    padding: 10px 18px 6px;
  }

  .whole {
    display: block;
    width: 100%;
    padding: 0;
    border: 0;
    background: transparent;
    text-align: left;
  }

  /* All of the card chooses it. */
  .whole::after {
    content: "";
    position: absolute;
    inset: 0;
    border-radius: 8px;
  }

  .whole:focus-visible {
    outline: 0;
  }

  .whole:focus-visible::after {
    outline: 3px solid var(--focus);
    outline-offset: 2px;
  }

  .only {
    position: absolute;
    top: 0;
    right: 0;
    height: 84px;
  }

  .how {
    margin-left: auto;
    font-size: 14px;
    font-weight: 600;
    text-align: right;
    color: var(--ink);
  }

  .missing,
  .missing .how {
    color: var(--bad);
  }

  .through,
  .add {
    min-height: 48px;
    border-radius: 8px;
    font-weight: 600;
  }

  .add {
    border: 1px dashed var(--ink);
    background: transparent;
    font-weight: 400;
  }

  .title {
    display: flex;
    align-items: baseline;
    gap: 8px;
  }

  .title b {
    font-size: 20px;
    line-height: 26px;
    overflow-wrap: anywhere;
  }

  svg {
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .file {
    font-size: 14px;
    color: var(--tech);
  }

  .badge {
    margin-left: auto;
    flex: none;
    font-size: 14px;
    color: var(--ink-2);
  }

  .about {
    display: block;
    font-size: 15px;
    line-height: 22px;
    color: var(--ink-2);
  }

  .sockets {
    display: flex;
    justify-content: space-between;
    margin: 6px -18px 0;
  }

  .sockets > div:first-child {
    flex: 1;
  }

  .socket {
    position: relative;
    width: 100%;
    display: flex;
    gap: 8px;
    border: 0;
    background: transparent;
    text-align: left;
    color: var(--color);
    min-height: 28px;
    padding: 0 18px;
    font-size: 15px;
    line-height: 28px;
    font-weight: 500;
  }

  .out {
    justify-content: flex-end;
    color: var(--midi);
  }

  /* With cables, nobody needs to read where they go. */
  .link {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
    font-weight: 400;
    color: var(--ink-2);
  }

  @media (max-width: 1079px) {
    .link {
      position: static;
      width: auto;
      height: auto;
      clip-path: none;
      white-space: normal;
    }

    .to {
      display: block;
      font-size: 15px;
      line-height: 28px;
    }
  }
</style>
