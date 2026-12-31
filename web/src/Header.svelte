<script lang="ts">
  import Icon from "./Icon.svelte";
  import LoadMeter from "./LoadMeter.svelte";
  import type { Link } from "./lib/link.svelte";
  import { preferences } from "./lib/prefs.svelte";

  const { link }: { link: Link } = $props();
  const w = $derived(preferences.words);
</script>

<header>
  <b>MidiWeaver</b>
  {#if link.known}
    <nav aria-label={w.sections}><a href="#setup" aria-current="page">{w.setup}</a></nav>
  {/if}
  <div class="space"></div>
  {#if link.known && link.load}<LoadMeter load={link.load} config={link.config} />{/if}
  <button
    onclick={() => preferences.nextLanguage()}
    aria-label={w.languageLabel}
    lang={preferences.language === "fr" ? "en" : "fr"}>{w.languageNext}</button
  >
  <button
    onclick={() => preferences.nextLook()}
    aria-label={preferences.look === "dark" ? w.toLight : w.toDark}
  >
    <Icon name={preferences.look === "dark" ? "sun" : "moon"} />
  </button>
  {#if link.known}
    <button class="panic" onclick={() => link.panic()} disabled={!link.live}>{w.panic}</button>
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

  .space {
    flex: 1;
  }

  a {
    display: block;
    padding: 10px 0;
    color: inherit;
    text-decoration: none;
    box-shadow: inset 0 -3px 0 var(--on-bar);
  }

  button {
    min-width: 44px;
    min-height: 44px;
    padding: 0 10px;
    display: grid;
    place-items: center;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: transparent;
    font-weight: 600;
  }

  .panic {
    padding: 0 16px;
    font-weight: 400;
  }

  button:disabled {
    opacity: 0.45;
    cursor: default;
  }

  @media (max-width: 600px) {
    header {
      padding: 10px 16px;
      gap: 8px;
    }

    nav {
      display: none;
    }
  }
</style>
