<script lang="ts">
  import type { Link } from "./lib/link.svelte";
  import { preferences } from "./lib/prefs.svelte";

  const { link }: { link: Link } = $props();
  const w = $derived(preferences.words);
  let code = $state("");
  let busy = $state(false);
  let wrong = $state<"wrongCode" | "noServer" | null>(null);

  async function enter(event: SubmitEvent) {
    event.preventDefault();
    if (busy || !code.trim()) return;
    busy = true;
    wrong = null;
    const right = await link.enter(code);
    busy = false;
    if (right === null) wrong = "noServer";
    if (right === false) wrong = "wrongCode";
  }
</script>

<main>
  <form onsubmit={enter}>
    <h1>{w.codeTitle}</h1>
    <p>{w.codeHelp} <code>midiweaver web-code</code></p>
    <label for="code">{w.code}</label>
    <div>
      <input
        id="code"
        bind:value={code}
        maxlength="20"
        autocomplete="off"
        autocapitalize="none"
        spellcheck="false"
        aria-invalid={wrong !== null}
        aria-describedby="wrong"
      />
      <button disabled={busy}>{w.enter}</button>
    </div>
    <p id="wrong" role="alert">{wrong ? w[wrong] : ""}</p>
  </form>
</main>

<style>
  main {
    padding: 28px 16px;
  }

  form {
    max-width: 440px;
    margin: 0 auto;
    padding: 24px;
    border-radius: 8px;
    background: var(--card);
    box-shadow: 0 1px 2px rgb(0 0 0 / 22%);
  }

  h1 {
    margin: 0 0 8px;
    font-size: 20px;
  }

  p {
    margin: 0 0 20px;
  }

  label {
    font-weight: 500;
  }

  div {
    display: flex;
    gap: 8px;
    margin: 4px 0 8px;
  }

  input {
    flex: 1;
    min-width: 0;
    min-height: 44px;
    padding: 0 12px;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--card);
    font: 18px ui-monospace, Menlo, Consolas, monospace;
  }

  button {
    min-height: 44px;
    padding: 0 20px;
    border: 0;
    border-radius: 6px;
    background: var(--ink);
    color: var(--on-ink);
    font-weight: 600;
  }

  button:disabled {
    opacity: 0.45;
  }

  #wrong {
    min-height: 22px;
    margin: 0;
    color: var(--bad);
    font-weight: 500;
  }
</style>
