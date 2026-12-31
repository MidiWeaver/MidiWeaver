<!-- Nothing goes back to the setup by surprise. -->
<script lang="ts">
  import type { Link } from "../lib/link.svelte";
  import { preferences } from "../lib/prefs.svelte";

  const { link }: { link: Link } = $props();
  const s = $derived(preferences.words.stage);
</script>

<main>
  <h1>{s.over}</h1>
  <p>{s.overHelp}</p>
  <div>
    <button class="main" onclick={() => (link.over = false)}>{s.back}</button>
    <button class="plain" disabled={!link.online} onclick={() => link.setStage(true)}>
      {s.again}
    </button>
  </div>
</main>

<style>
  main {
    max-width: 508px;
    margin: 18vh auto 0;
    padding: 24px;
  }

  h1 {
    margin: 0 0 8px;
    font-size: 28px;
    line-height: 1.2;
  }

  p {
    margin: 0 0 20px;
  }

  div {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
  }
</style>
