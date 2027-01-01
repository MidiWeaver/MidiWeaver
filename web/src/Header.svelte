<script lang="ts">
  import icon from "../../media/midiweaver-icon.svg";
  import logo from "../../media/midiweaver-logo.svg";
  import DraftBar from "./DraftBar.svelte";
  import Icon from "./Icon.svelte";
  import Languages from "./Languages.svelte";
  import { HELP, address, helpOfFile } from "./lib/help";
  import LoadMeter from "./LoadMeter.svelte";
  import type { Desk } from "./lib/desk.svelte";
  import { preferences } from "./lib/prefs.svelte";

  type Page = "setup" | "patches" | "devices" | "settings" | "files";
  const { desk, page }: { desk: Desk; page: Page } = $props();
  const { link } = $derived(desk);
  const w = $derived(preferences.words);
  const help = $derived.by(() => {
    if (!link.known) return HELP.enter;
    return page === "files" ? helpOfFile(desk.file) : HELP[page];
  });
</script>

<header>
  <!-- With the name where there is room for it, if not the icon alone. -->
  <picture class={{ alone: !link.known }}>
    {#if link.known}<source media="(max-width: 1599px)" srcset={icon} />{/if}
    <img src={logo} alt="MidiWeaver" />
  </picture>
  {#if link.known}
    <nav aria-label={w.sections}>
      <a href="#setup" aria-current={page === "setup" ? "page" : undefined}>{w.setup}</a>
      <a href="#patches" aria-current={page === "patches" ? "page" : undefined}>{w.patches}</a>
      <a href="#devices" aria-current={page === "devices" ? "page" : undefined}>
        {w.devices.title}
        {#if desk.away}
          <span class="away" title={w.devices.away(desk.away)}>
            <span aria-hidden="true">{desk.away}</span>
            <span class="said">, {w.devices.away(desk.away)}</span>
          </span>
        {/if}
      </a>
      <a href="#settings" aria-current={page === "settings" ? "page" : undefined}>
        {w.board.settings}
      </a>
      <a href={`#files/${desk.file}`} aria-current={page === "files" ? "page" : undefined}>
        {w.files.title}
      </a>
    </nav>
  {/if}
  <div class="space"></div>
  {#if link.known && link.load}<LoadMeter load={link.load} config={link.config} />{/if}
  <a
    class="own"
    href={address(help)}
    target="_blank"
    rel="noreferrer"
    title={w.helpTitle}
    aria-label={w.help}
  >
    <Icon name="help" />
  </a>
  <Languages />
  <button
    class="own"
    onclick={() => preferences.nextLook()}
    aria-label={preferences.look === "dark" ? w.toLight : w.toDark}
  >
    <Icon name={preferences.look === "dark" ? "sun" : "moon"} />
  </button>
  {#if link.known && (page === "patches" || page === "devices" || page === "files" || desk.draft.changed.length)}
    <div class="draft"><DraftBar {desk} /></div>
  {/if}
  {#if link.known}
    <button class="own panic" onclick={() => link.panic()} disabled={!link.live}>{w.panic}</button>
  {/if}
</header>

<style>
  header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 20px;
    padding: 12px 28px;
    background: var(--bar);
    color: var(--on-bar);
  }

  img {
    height: 36px;
    display: block;
  }

  .space {
    flex: 1;
  }

  nav,
  .draft {
    display: flex;
    align-items: center;
    gap: 20px;
  }

  .draft {
    gap: 8px;
  }

  a {
    padding: 10px 0;
    color: var(--bar-2);
    text-decoration: none;
  }

  a[aria-current] {
    color: inherit;
    box-shadow: inset 0 -3px 0 var(--on-bar);
  }

  .away > [aria-hidden] {
    min-width: 22px;
    margin-left: 2px;
    padding: 1px 6px;
    display: inline-block;
    border-radius: 11px;
    background: var(--bar-bad);
    color: var(--bar);
    font-size: 14px;
    font-weight: 600;
    text-align: center;
  }

  .own {
    min-width: 44px;
    min-height: 44px;
    padding: 0 10px;
    display: grid;
    place-items: center;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: transparent;
    color: inherit;
    font-weight: 600;
  }

  .panic {
    padding: 0 16px;
    font-weight: 400;
  }

  /* On one line. */
  @media (max-width: 1500px) {
    header {
      gap: 8px 12px;
    }

    nav {
      gap: 16px;
    }
  }

  @media (max-width: 1280px) {
    header {
      padding: 12px 20px;
      gap: 8px;
    }
  }

  @media (max-width: 1150px) {
    picture:not(.alone) {
      display: none;
    }
  }

  /* At the bottom of the page instead. */
  @media (max-width: 1079px) {
    .draft {
      display: none;
    }
  }

  @media (max-width: 600px) {
    header {
      padding: 10px 16px;
      gap: 8px;
    }

    img {
      height: 30px;
    }

    nav {
      width: 100%;
      justify-content: space-between;
      gap: 10px;
      white-space: nowrap;
    }
  }
</style>
