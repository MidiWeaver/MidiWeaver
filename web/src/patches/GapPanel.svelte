<!-- What can be put at a place of a line. -->
<script lang="ts">
  import Help from "../Help.svelte";
  import type { Bench } from "../lib/bench.svelte";
  import { HELP } from "../lib/help";
  import { type NodeName, NODES, type Offer, offers } from "../lib/patch";
  import { putNode } from "../lib/patch-edit";
  import { preferences } from "../lib/prefs.svelte";
  import NodeTitle from "./NodeTitle.svelte";
  import { kindText, wordsOf } from "./words";

  const { bench, line, place }: { bench: Bench; line: number; place: number } = $props();
  const w = $derived(preferences.words);
  const p = $derived(w.patch);
  const now = $derived(bench.lines[line]);
  const kind = $derived(now?.kinds[place] ?? null);
  const all = $derived(
    bench.file && now ? offers(bench.file, now.flow, place, bench.tempo !== null) : [],
  );
  const ends = $derived(all.filter(({ ends }) => ends));
  const others = $derived(all.filter(({ ends }) => !ends));
  const refused = $derived(
    NODES.filter((name) => !all.some((offer) => offer.name === name)),
  );
  const wanted = $derived(
    now?.state === "open" ? w.and([...new Set(now.target.wants.map((each) => p.wanted[each]))]) : "",
  );

  const put = ({ node }: Offer) =>
    bench.edit((file) => {
      putNode(file, line, place, structuredClone(node));
      return { what: "node", line, place };
    });
</script>

{#snippet list(offers: Offer[])}
  {#each offers as offer (offer.name)}
    {const [title, help] = $derived(wordsOf(offer.name as NodeName, w))}
    <button class="offer" onclick={() => put(offer)}>
      <b><NodeTitle name={offer.name} {title} /></b><span class="small">{help}</span>
    </button>
  {/each}
{/snippet}

{#if now}
  <div>
    <div class="titled">
      <h2>{kind ? p.becomes[kind] : p.add}</h2>
      <Help page={HELP.nodes} about={p.add} />
    </div>
    {#if kind}<p>{p.carries[kind]}</p>{/if}
    {#if wanted}<p>{p.wants(now.target.name, wanted)}</p>{/if}
  </div>
  {#if kind}
    <p class="legend">
      <span class={["dash", kind]} style:--color="var(--{kind === "none" ? "ink" : kind})"></span>
      {kind === "none" ? p.alone : kindText(kind, w)}
    </p>
  {/if}
  {#if !kind}
    <p>{now.kinds[0] === null ? p.noSource : p.refuses}</p>
  {:else if !all.length}
    <p>{p.noOffer}</p>
  {/if}
  {#if ends.length}
    <section>
      <h3>{p.ends}</h3>
      {@render list(ends)}
    </section>
  {/if}
  {#if others.length}
    <section>
      <h3>{ends.length ? p.first : p.fits}</h3>
      {@render list(others)}
    </section>
  {/if}
  {#if all.length && refused.length}
    <section>
      <h3>{p.refuses}</h3>
      <p class="small">
        {#each refused as name, at (name)}{at ? ", " : ""}<NodeTitle
            {name}
            title={wordsOf(name, w)[0]}
          />{/each}
      </p>
    </section>
  {/if}
{/if}

<style>
  section {
    display: grid;
    gap: 6px;
  }

  .legend {
    margin: 0;
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .dash {
    width: 28px;
    border-top: 4px solid var(--color);
  }

  .dash.duration {
    border-top-style: dotted;
  }

  .offer {
    min-height: 44px;
    padding: 8px 12px;
    border: 0;
    border-radius: 6px;
    background: var(--card);
    box-shadow: 0 1px 2px rgb(0 0 0 / 22%);
    text-align: left;
  }

  .offer span {
    display: block;
  }
</style>
