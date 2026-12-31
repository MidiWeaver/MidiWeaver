<script lang="ts">
  import { MediaQuery } from "svelte/reactivity";
  import Icon from "../Icon.svelte";
  import FileText from "../devices/FileText.svelte";
  import { type Bench, hashOf } from "../lib/bench.svelte";
  import { pathOf } from "../lib/doc";
  import { preferences } from "../lib/prefs.svelte";
  import Editor from "./Editor.svelte";
  import EndPanel from "./EndPanel.svelte";
  import GapPanel from "./GapPanel.svelte";
  import LinePanel from "./LinePanel.svelte";
  import List from "./List.svelte";
  import NewPatch from "./NewPatch.svelte";
  import NodePanel from "./NodePanel.svelte";
  import ParamPanel from "./ParamPanel.svelte";
  import PatchPanel from "./PatchPanel.svelte";
  import PlugPanel from "./PlugPanel.svelte";

  const { bench }: { bench: Bench } = $props();
  const w = $derived(preferences.words);
  const p = $derived(w.patch);
  /** Too narrow for both: the panel takes the place of the patch. */
  const narrow = new MediaQuery("max-width: 1079px");
  const { draft, link } = $derived(bench.desk);
  const { name, file } = $derived(bench);
  const picked = $derived(bench.picked);
  let isNew = $state(false);
  const isOpen = $derived(name === null ? isNew : picked !== null);
  const plug = $derived(picked?.what === "plug" ? file?.[picked.side]?.[picked.name] : undefined);
  const param = $derived(picked?.what === "param" ? file?.params?.[picked.name] : undefined);

  $effect(() => {
    void name;
    isNew = false;
  });
  $effect(() => {
    if (link.online && name !== null) return bench.try();
  });
  // The Pi has nothing to calculate for another page.
  $effect(() => () => void link.try(null));

  let panel = $state<HTMLElement>();
  /** What is chosen, and not its content. */
  const place = $derived(JSON.stringify(picked));
  $effect(() => {
    void place;
    void isNew;
    if (narrow.current) window.scrollTo(0, 0);
    else panel?.scrollTo(0, 0);
  });
  const close = () => {
    isNew = false;
    bench.pick(null);
  };
</script>

<main class={{ open: isOpen, wide: name === null && !isNew }}>
  {#if !narrow.current || !isOpen}
    <div class="body">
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
      {#if name === null}
        <List {bench} oncreate={() => (isNew = true)} />
      {:else}
        <a class="back" href={hashOf(null)}><Icon name="back" /><span>{p.list}</span></a>
        {#if file}<Editor {bench} {file} {name} />{:else}<p class="gone">{p.gone}</p>{/if}
      {/if}
    </div>
  {/if}
  {#if name === null ? isNew : file && (!narrow.current || isOpen)}
    <aside bind:this={panel}>
      {#if narrow.current || name === null}
        <button class="back" onclick={close}>
          <Icon name="back" /><span>{name === null ? p.list : p.back}</span>
        </button>
      {/if}
      {#if name === null}
        <NewPatch {bench} />
      {:else if file}
        {#key place}
          {#if picked?.what === "node"}
            <NodePanel {bench} line={picked.line} place={picked.place} />
          {:else if picked?.what === "gap"}
            <GapPanel {bench} line={picked.line} place={picked.place} />
          {:else if picked?.what === "end"}
            <EndPanel {bench} line={picked.line} />
          {:else if picked?.what === "line"}
            <LinePanel {bench} />
          {:else if picked?.what === "plug" && plug}
            <PlugPanel {bench} side={picked.side} name={picked.name} {plug} />
          {:else if picked?.what === "param" && param}
            <ParamPanel {bench} name={picked.name} {param} />
          {:else}
            <PatchPanel {bench} {file} />
          {/if}
        {/key}
        <FileText {draft} file={pathOf(name)} />
      {/if}
    </aside>
  {/if}
  <!-- On a phone, the patch is its own panel. -->
  {#if narrow.current && !isOpen && name !== null && file}
    <aside class="under">
      <PatchPanel {bench} {file} />
      <FileText {draft} file={pathOf(name)} />
    </aside>
  {/if}
</main>

<style>
  main {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 420px;
    align-items: start;
  }

  main.wide {
    grid-template-columns: minmax(0, 1fr);
  }

  .body {
    min-height: calc(100vh - 68px);
    display: flex;
    flex-direction: column;
  }

  .body > :global(.try) {
    margin-top: auto;
  }

  .note {
    margin: 14px 28px 0;
    padding: 14px 18px;
    border-radius: 8px;
    background: var(--tint);
  }

  .note p {
    margin: 2px 0 10px;
  }

  .back {
    min-height: 44px;
    padding: 0;
    display: flex;
    align-items: center;
    gap: 4px;
    border: 0;
    background: transparent;
    color: inherit;
    text-decoration: underline;
    text-underline-offset: 3px;
  }

  .body > .back {
    margin: 8px 28px -12px;
    align-self: flex-start;
  }

  .gone {
    padding: 20px 28px;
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

  main :global {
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

    .body {
      min-height: 0;
    }

    aside {
      position: static;
      max-width: 620px;
      max-height: none;
      margin: 0 auto;
      padding-top: 10px;
    }

    aside.under {
      max-width: none;
      min-height: 0;
      padding-top: 20px;
    }

    main.open {
      background: var(--side);
    }
  }

  @media (max-width: 600px) {
    aside {
      padding: 8px 16px 24px;
    }

    .body > .back {
      margin: 6px 16px -8px;
    }
  }
</style>
