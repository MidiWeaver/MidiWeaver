<!-- All the patches of the folder. -->
<script lang="ts">
  import Problems from "../Problems.svelte";
  import { type Bench, hashOf } from "../lib/bench.svelte";
  import { patchesOf, pathOf } from "../lib/doc";
  import { linesOf } from "../lib/patch";
  import { preferences } from "../lib/prefs.svelte";

  const { bench, oncreate }: { bench: Bench; oncreate: () => void } = $props();
  const w = $derived(preferences.words);
  const p = $derived(w.patch);
  const { draft, link } = $derived(bench.desk);
  const problems = $derived([...draft.errors, ...(link.config?.warnings ?? [])]);
  const all = $derived(
    patchesOf(draft.doc)
      .toSorted((a, b) => a.localeCompare(b))
      .map((name) => {
        const file = draft.doc[pathOf(name)];
        const scenes = [...new Set(bench.usedIn(name))];
        const isEverywhere = scenes.includes(null);
        return {
          name,
          about: link.config?.patches[name]?.about,
          lines: file ? linesOf(file) : [],
          isWrong:
            problems.some(({ file }) => file.endsWith(pathOf(name))) ||
            (file && linesOf(file).some(({ state }) => state !== "whole")),
          used: isEverywhere
            ? p.used(p.everywhere)
            : scenes.length
              ? p.used(w.and(scenes.map(String)))
              : p.unused,
        };
      }),
  );
</script>

<div class="list">
  <div>
    <h1>{p.list}</h1>
    <p>{p.help}</p>
  </div>
  {#if draft.errors.length}
    <Problems
      title={w.devices.cannotApply}
      help={w.devices.cannotApplyHelp}
      problems={draft.errors}
    />
  {/if}
  <div class="cards">
    {#each all as { name, about, lines, isWrong, used } (name)}
      <a href={hashOf(name)}>
        <b>{name}</b>
        {#if about}<span>{about}</span>{/if}
        <span class="lines" aria-hidden="true">
          {#each lines as { kinds, flow }, line (line)}
            <span>
              {#each kinds as kind, place (place)}
                <i
                  class={{ dotted: kind === "duration" }}
                  style:--color={!kind || kind === "none" ? "var(--line)" : `var(--${kind})`}
                ></i>
                {#if place < (flow.through?.length ?? 0)}<u></u>{/if}
              {/each}
            </span>
          {/each}
        </span>
        <span class="small">{used}</span>
        {#if isWrong}<span class="wrong">{p.wrong}</span>{/if}
      </a>
    {/each}
    <button class="dashed" onclick={oncreate}>{p.create}</button>
  </div>
</div>

<style>
  .list {
    padding: 20px 28px 28px;
    display: grid;
    gap: 16px;
  }

  .list > :global(section) {
    margin: 0;
  }

  h1 {
    margin: 0;
    font-size: 21px;
    line-height: 1.2;
  }

  p {
    margin: 4px 0 0;
  }

  .cards {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(290px, 1fr));
    gap: 14px;
  }

  a {
    padding: 14px 18px;
    display: flex;
    flex-direction: column;
    gap: 4px;
    border-radius: 8px;
    background: var(--card);
    box-shadow: 0 1px 2px rgb(0 0 0 / 22%);
    color: inherit;
    text-decoration: none;
  }

  a b {
    font-size: 20px;
    line-height: 1.3;
    overflow-wrap: anywhere;
  }

  .lines {
    margin: 8px 0;
    display: grid;
    gap: 7px;
  }

  .lines > span {
    display: flex;
    align-items: center;
  }

  i {
    flex: 1;
    border-top: 3px solid var(--color);
  }

  i.dotted {
    border-top-style: dotted;
  }

  u {
    width: 20px;
    height: 12px;
    border: 2px solid var(--ink);
    border-radius: 3px;
  }

  .small {
    margin-top: auto;
  }

  .wrong {
    color: var(--bad);
    font-weight: 600;
  }

  .dashed {
    min-height: 120px;
    font-weight: 600;
  }

  @media (max-width: 600px) {
    .list {
      padding: 14px 16px 20px;
    }

    .cards {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>
