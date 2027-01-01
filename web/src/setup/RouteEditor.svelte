<!-- What the chosen route is linked to, and its parameters. -->
<script lang="ts">
  import Help from "../Help.svelte";
  import { hashOf } from "../lib/bench.svelte";
  import type { Board, Source } from "../lib/board.svelte";
  import type { ParamFile } from "../lib/config";
  import { followed, pathOf } from "../lib/doc";
  import { settingText } from "../lib/face";
  import { HELP } from "../lib/help";
  import { preferences } from "../lib/prefs.svelte";
  import {
    type End,
    endsOf,
    followedBy,
    isInner,
    paramsOf,
    routeAt,
    setParam,
    startOf,
  } from "../lib/routes";
  import { settingOf } from "../lib/settings";
  import type { Route } from "../lib/studio";
  import Field from "../patches/Field.svelte";

  const { board, route }: { board: Board; route: Route } = $props();
  const w = $derived(preferences.words);
  const b = $derived(w.board);
  const { doc } = $derived(board.desk.draft);
  const file = $derived(routeAt(doc, route.place));
  const ends = $derived((side: "inputs" | "outputs") =>
    file && board.config ? endsOf(doc, file, side, board.config) : [],
  );
  /** Those that the patch sets by itself are not for the routes. */
  const params = $derived(
    Object.entries(paramsOf(doc, route.use)).filter(([name]) => !isInner(doc, route.use, name)),
  );
  const hasTempo = $derived(doc["setup.toml"].clock !== undefined);
  const isOwn = $derived(doc[pathOf(route.use)] !== undefined);

  const number = $derived(route.id.slice(2));
  const place = $derived(route.place);
  const from = (end: End): Source => ({
    what: "in",
    into: "inputs",
    id: `p:${number}|${end.name}`,
    name: end.name,
    kind: end.kind,
    place,
  });
  const out = (end: End): Source => ({
    what: "out",
    id: `q:${number}|${end.name}`,
    name: end.name,
    place,
  });
  const label = (side: "inputs" | "outputs", name: string) =>
    isOwn ? name : side === "inputs" ? b.receives : b.goesTo;
  const set = (name: string, value: unknown, gesture = "") =>
    board.edit(place, (route) => setParam(route, name, value), gesture);
  const now = (name: string, param: ParamFile) => file?.params?.[name] ?? startOf(param);
</script>

{#snippet links(title: string, names: string[], needed: boolean, source: Source, cut: (name: string) => void)}
  <div class="end">
    <b>{title}</b>
    {#each names as name (name)}
      <span class="linked">
        {name}
        <button aria-label={b.unlinkOf(name)} title={b.unlink} onclick={() => cut(name)}>
          <svg aria-hidden="true" width="14" height="14" viewBox="0 0 14 14">
            <path d="M2 2L12 12M12 2L2 12" />
          </svg>
        </button>
      </span>
    {/each}
    {#if needed}<span class="needed">{b.toLink}</span>{/if}
    <button class="quiet" aria-label={b.linkOf(source.name)} onclick={() => board.link(source)}>
      {b.link}
    </button>
  </div>
{/snippet}

<div class="editor" {@attach (box) => box.scrollIntoView({ block: "nearest" })}>
  {#each ends("inputs") as end (end.name)}
    {@render links(
      label("inputs", end.name),
      end.names,
      !end.names.length && !end.optional,
      from(end),
      (name) => board.unplug(place, "inputs", end.name, name),
    )}
  {/each}
  {#each ends("outputs") as end (end.name)}
    {@render links(
      label("outputs", end.name),
      end.names,
      !end.names.length && !end.optional,
      out(end),
      (name) => board.unplug(place, "outputs", end.name, name),
    )}
  {/each}
  {#each params as [name, param] (name)}
    {const kind = $derived(followed(param))}
    {const control = $derived(file ? followedBy(doc, file, name) : null)}
    {const setting = $derived(settingOf(param))}
    {const title = $derived(isOwn ? name : (w.patch.settings[name] ?? name))}
    {const source = $derived<Source | null>(
      kind && { what: "in", into: "params", id: `p:${number}|${name}`, name, kind, place },
    )}
    {#if control !== null && source}
      {@render links(title, [control], false, source, (name) =>
        board.unplug(place, "inputs", source.name, name),
      )}
    {:else}
      <div class="param">
        <div class="end">
          <b>{title}</b>
          {#if param.default !== undefined && file?.params?.[name] !== undefined}
            <button class="quiet" aria-label={b.usualOf(name)} onclick={() => set(name, undefined)}>
              {b.usual}
            </button>
          {/if}
          {#if source}
            <button class="quiet" aria-label={b.linkOf(name)} onclick={() => board.link(source)}>
              {b.link}
            </button>
          {/if}
        </div>
        {#if param.type === "selector"}
          <select
            class="entry"
            aria-label={title}
            value={Number(now(name, param))}
            onchange={({ currentTarget }) => set(name, Number(currentTarget.value))}
          >
            {#each param.options ?? [] as option, at (at)}
              <option value={at}>{param.names?.[at] ?? settingText(option, w)}</option>
            {/each}
          </select>
        {:else if setting}
          <Field
            {setting}
            value={now(name, param)}
            label={title}
            {hasTempo}
            onvalue={(value, goesOn) => set(name, value, goesOn ? `${route.id} ${name}` : "")}
          />
        {/if}
      </div>
    {/if}
  {/each}
  <div class="ways">
    {#if isOwn}<a class="plain" href={hashOf(route.use)}>{w.patch.edit}</a>{/if}
    <button class="danger" onclick={() => board.drop(place)}>{b.dropRoute}</button>
    {#if !isOwn}<Help page={HELP.system} about={route.use} />{/if}
  </div>
</div>

<style>
  .editor {
    position: relative;
    z-index: 1;
    margin: 8px 0 8px;
    padding-top: 10px;
    display: grid;
    gap: 6px;
    border-top: 1px solid var(--card-track);
    /* On a phone, the draft is at the bottom. */
    scroll-margin: 20px 0 90px;
  }

  .end,
  .ways {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 8px;
  }

  .end > b {
    margin-right: auto;
  }

  .linked {
    padding-left: 10px;
    display: flex;
    align-items: center;
    border-radius: 6px;
    background: var(--code);
    overflow-wrap: anywhere;
  }

  .linked button {
    width: 36px;
    height: 36px;
    display: grid;
    place-items: center;
    border: 0;
    background: transparent;
  }

  svg {
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
    stroke-linecap: round;
  }

  .needed {
    font-weight: 500;
    color: var(--bad);
  }

  .quiet {
    font-size: 15px;
    color: var(--ink-2);
  }

  select {
    width: 100%;
    font-weight: 500;
  }

  .ways {
    margin-top: 8px;
  }

  a {
    display: flex;
    align-items: center;
    color: inherit;
    text-decoration: none;
  }
</style>
