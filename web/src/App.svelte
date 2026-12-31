<script lang="ts">
  import Enter from "./Enter.svelte";
  import Header from "./Header.svelte";
  import Problems from "./Problems.svelte";
  import Setup from "./Setup.svelte";
  import { Link } from "./lib/link.svelte";
  import { preferences } from "./lib/prefs.svelte";

  const link = new Link();
  link.start();
  const w = $derived(preferences.words);
  const engine = $derived(link.engine);

  $effect(() => {
    document.documentElement.lang = preferences.language;
    document.documentElement.dataset.look = preferences.look;
  });
</script>

<Header {link} />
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
{#if link.known === false}
  <Enter {link} />
{:else if link.errors.length}
  <Problems title={w.errors} help={w.errorsHelp} problems={link.errors} />
{:else if link.config}
  <Setup {link} config={link.config} />
{:else}
  <p class="wait">{link.known === null && !link.online ? w.noServer : w.waiting}</p>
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
