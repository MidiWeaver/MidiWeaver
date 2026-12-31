<script lang="ts">
  import Plug from "./Plug.svelte";
  import type { Choice } from "./lib/choice.svelte";
  import { preferences } from "./lib/prefs.svelte";
  import type { Studio } from "./lib/studio";

  const { studio, choice }: { studio: Studio; choice: Choice } = $props();
  const w = $derived(preferences.words);
</script>

{#each studio.routes as route (route.id)}
  {const [only, ...others] = $derived(route.outputs)}
  <button
    class={["card route", { dim: !choice.opens(route.id), chosen: choice.lit }]}
    {...choice.of(route.id)}
  >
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
    <span class="sockets">
      <span>
        {#each route.inputs as socket (socket.id)}
          <span
            class={["socket", { dim: !choice.shows(socket.id) }]}
            style:color="var(--{socket.kind})"
          >
            <Plug id={socket.id} kind={socket.kind} square={socket.parameter} />
            {socket.parameter ? w.sets(socket.name) : socket.name}
            {#if socket.to.length}<span class="link">← {w.and(socket.to)}</span>{/if}
          </span>
        {/each}
      </span>
      {#if others.length}
        <span>
          {#each route.outputs as socket (socket.id)}
            <span class="socket out">
              {socket.name}
              {#if socket.to.length}<span class="link">→ {w.and(socket.to)}</span>{/if}
              <Plug id={socket.id} kind={socket.kind} right />
            </span>
          {/each}
        </span>
      {/if}
    </span>
    {#if only && !others.length}
      <Plug id={only.id} kind={only.kind} right />
      {#if only.to.length}<span class="link to">→ {w.and(only.to)}</span>{/if}
    {/if}
  </button>
{/each}

<style>
  .route {
    display: block;
    width: 100%;
    padding: 10px 18px 6px;
    border: 0;
    text-align: left;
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

  .socket {
    position: relative;
    display: block;
    min-height: 28px;
    padding: 0 18px;
    font-size: 15px;
    line-height: 28px;
    font-weight: 500;
  }

  .out {
    text-align: right;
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
