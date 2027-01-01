<!-- The languages, each one in its own words. -->
<script lang="ts">
  import Icon from "./Icon.svelte";
  import { preferences } from "./lib/prefs.svelte";
  import { languages } from "./lib/words";

  const w = $derived(preferences.words);
  const now = $derived(preferences.language);
  let open = $state(false);
  let whole: HTMLElement;
  let button: HTMLButtonElement;

  async function choose(code: string) {
    if (code !== now && !(await preferences.speak(code))) return;
    open = false;
    button.focus();
  }

  /** With the arrows too, as in any list. */
  function move(event: KeyboardEvent) {
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (!open || !step) return;
    event.preventDefault();
    const all = [...whole.querySelectorAll<HTMLElement>("li button")];
    const from = all.indexOf(document.activeElement as HTMLElement);
    all.at((from + step) % all.length)?.focus();
  }
</script>

<svelte:window
  onkeydown={(event) => {
    if (event.key !== "Escape" || !open) return;
    open = false;
    button.focus();
  }}
  onpointerdown={(event) => !whole.contains(event.target as Node) && (open = false)}
/>

<div class="languages" bind:this={whole} onkeydown={move} role="presentation">
  <button
    class="now"
    bind:this={button}
    aria-expanded={open}
    aria-label={w.languages}
    title={w.languages}
    onclick={() => {
      open = !open;
      preferences.failed = null;
    }}
  >
    <Icon name="globe" /><span class="code">{now}</span>
  </button>
  {#if open}
    <div class="all">
      <ul>
        {#each languages as { code, name } (code)}
          <li>
            <button lang={code} aria-current={code === now || undefined} onclick={() => choose(code)}>
              <span class="badge code" aria-hidden="true">{code}</span>{name}
            </button>
          </li>
        {/each}
      </ul>
      {#if preferences.failed}<p role="alert">{w.languageFailed}</p>{/if}
    </div>
  {/if}
</div>

<style>
  .languages {
    position: relative;
  }

  .now {
    min-height: 44px;
    padding: 0 10px;
    display: flex;
    align-items: center;
    gap: 6px;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: transparent;
    font-weight: 600;
  }

  .code {
    text-transform: uppercase;
  }

  .all {
    position: absolute;
    z-index: 5;
    top: calc(100% + 8px);
    right: 0;
    min-width: 200px;
    max-height: 60vh;
    overflow-y: auto;
    padding: 6px;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--card);
    color: var(--ink);
    box-shadow: 0 6px 24px rgb(0 0 0 / 25%);
  }

  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li button {
    width: 100%;
    min-height: 44px;
    padding: 0 10px;
    display: flex;
    align-items: center;
    gap: 12px;
    border: 0;
    border-radius: 5px;
    background: transparent;
    text-align: left;
    white-space: nowrap;
  }

  li button:hover {
    background: var(--code);
  }

  .badge {
    min-width: 36px;
    padding: 3px 6px;
    border: 1px solid var(--line);
    border-radius: 5px;
    font-size: 14px;
    font-weight: 600;
    text-align: center;
  }

  li button[aria-current] {
    font-weight: 600;
  }

  [aria-current] .badge {
    border-color: var(--ink);
    background: var(--ink);
    color: var(--on-ink);
  }

  p {
    margin: 6px 10px;
    color: var(--bad);
  }

  @media (max-width: 600px) {
    .all {
      left: 0;
      right: auto;
    }
  }
</style>
