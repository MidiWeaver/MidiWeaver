<script lang="ts">
  import { type ComponentProps, untrack } from "svelte";
  import DraftBar from "./DraftBar.svelte";
  import Enter from "./Enter.svelte";
  import Header from "./Header.svelte";
  import Problems from "./Problems.svelte";
  import Setup from "./Setup.svelte";
  import FilesPage from "./files/Page.svelte";
  import DevicesPage from "./devices/Page.svelte";
  import { Bench } from "./lib/bench.svelte";
  import { Board } from "./lib/board.svelte";
  import { Desk } from "./lib/desk.svelte";
  import type { File } from "./lib/draft.svelte";
  import { Link } from "./lib/link.svelte";
  import { preferences } from "./lib/prefs.svelte";
  import LogPanel from "./log/Panel.svelte";
  import PatchesPage from "./patches/Page.svelte";
  import SettingsPage from "./settings/Page.svelte";
  import Over from "./stage/Over.svelte";
  import StagePage from "./stage/Page.svelte";

  type PageName = ComponentProps<typeof Header>["page"];

  const link = new Link();
  link.start();
  const desk = new Desk(link);
  const bench = new Bench(desk);
  const board = new Board(desk);
  const w = $derived(preferences.words);
  const engine = $derived(link.engine);

  /** `#patches/bass` opens a patch. */
  function pageNow() {
    const [page, patch, name] = location.hash.slice(1).split("/");
    if (page === "files") {
      desk.file = (name ? `${patch}/${name}` : patch || "setup.toml") as File;
      return page;
    }
    if (page !== "patches") return page === "devices" || page === "settings" ? page : "setup";
    bench.open(patch ? decodeURIComponent(patch) : null);
    return "patches";
  }
  let page = $state<PageName>(pageNow());
  const changed = $derived(desk.draft.changed.length > 0);

  $effect(() => {
    const { config } = link;
    if (config) untrack(() => desk.draft.follow(config));
  });

  $effect(() => {
    void link.session;
    // Before, the draft is not that of the files.
    if (link.config) link.find(JSON.parse(desk.sought));
  });

  /** On stage, nobody reads it. */
  const isLogged = $derived(desk.log.isOpen && !!link.known && !link.stage?.on);
  $effect(() => {
    if (isLogged) return link.log((lines) => desk.log.hear(lines));
  });
  /** In the page of a patch, it is beside its trial. */
  const hasDrawer = $derived(isLogged && !(page === "patches" && bench.file));
  $effect(() => {
    const height = hasDrawer ? `${desk.log.height}px` : "0px";
    document.documentElement.style.setProperty("--drawer", `min(${height}, 100vh - 120px)`);
  });

  $effect(() => {
    document.documentElement.lang = preferences.language;
    document.documentElement.dataset.look = preferences.look;
  });
</script>

<svelte:window
  onhashchange={() => {
    page = pageNow();
    scrollTo(0, 0);
  }}
  onpopstate={() => (page = pageNow())}
  onbeforeunload={(event) => changed && event.preventDefault()}
/>
{#snippet notices()}
  {#if link.known && !link.online}
    <p class="notice bad" role="status">{w.offline}</p>
  {:else if link.known && engine && !engine.runs}
    <p class="notice" role="status">{engine.problem ?? w.notRunning}</p>
  {:else if link.known && engine?.problem}
    <p class="notice" role="status">{w.engineWaits}</p>
  {/if}
  {#if link.failed}
    <p class="notice bad" role="alert">
      {link.failed}
      <button class="plain" onclick={() => (link.failed = "")}>{w.close}</button>
    </p>
  {/if}
{/snippet}
{#if link.known && link.stage?.on}
  <StagePage {link}>{@render notices()}</StagePage>
{:else}
  <Header {desk} {page} />
  {@render notices()}
  {#if link.known === false}
    <Enter {link} />
  {:else if link.over}
    <Over {link} />
  {:else if page === "files" && link.known}
    <FilesPage {desk} file={desk.file} />
    {#if changed}<footer><DraftBar {desk} /></footer>{/if}
  {:else if link.errors.length}
    <Problems title={w.errors} help={w.errorsHelp} problems={link.errors} />
  {:else if link.config && desk.draft.unread.length}
    <!-- What the other pages show would not be what is written. -->
    {#if desk.draft.errors.length}
      <Problems
        title={w.devices.cannotApply}
        help={w.devices.cannotApplyHelp}
        problems={desk.draft.errors}
      />
    {:else}
      <p class="wait">{w.waiting}</p>
    {/if}
    <footer><DraftBar {desk} /></footer>
  {:else if link.config}
    {#if page === "devices"}
      <DevicesPage {desk} />
    {:else if page === "patches"}
      <PatchesPage {bench} />
    {:else if page === "settings"}
      <SettingsPage {desk} />
    {:else if board.config && board.studio}
      <Setup {board} config={board.config} drawn={board.studio} />
    {/if}
    {#if changed}<footer><DraftBar {desk} /></footer>{/if}
  {:else}
    <p class="wait">{link.known === null && !link.online ? w.noServer : w.waiting}</p>
  {/if}
  {#if hasDrawer}
    <div class="room"></div>
    <div class="drawer"><LogPanel log={desk.log} /></div>
  {/if}
{/if}

<style>
  .notice {
    margin: 0;
    padding: 8px 28px;
    min-height: 44px;
    display: flex;
    align-items: center;
    gap: 16px;
    background: var(--tint);
    font-weight: 500;
  }

  .bad {
    color: var(--bad);
  }

  /* The header holds it when there is room. */
  footer {
    display: none;
  }

  @media (max-width: 1079px) {
    footer {
      position: sticky;
      bottom: var(--drawer, 0px);
      z-index: 2;
      padding: 10px 16px;
      display: flex;
      align-items: center;
      gap: 8px;
      background: var(--bar);
      color: var(--on-bar);
    }

    footer > :global(.says) {
      margin-right: auto;
    }
  }

  .drawer {
    position: fixed;
    bottom: 0;
    left: 0;
    right: 0;
    z-index: 4;
    box-shadow: 0 -2px 8px rgb(0 0 0 / 22%);
  }

  /* So that nothing of the page stays under it. */
  .room {
    height: var(--drawer);
  }

  .wait {
    padding: 20px 28px;
    /* Usually shorter than what one can read. */
    animation: appear 0s 0.5s both;
  }

  @keyframes appear {
    from {
      visibility: hidden;
    }
  }
</style>
