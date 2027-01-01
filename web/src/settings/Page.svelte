<!-- What holds for the whole setup. -->
<script lang="ts">
  import DraftNotes from "../DraftNotes.svelte";
  import FileText from "../devices/FileText.svelte";
  import Help from "../Help.svelte";
  import type { Desk } from "../lib/desk.svelte";
  import { HELP } from "../lib/help";
  import { preferences } from "../lib/prefs.svelte";
  import Live from "./Live.svelte";
  import Panic from "./Panic.svelte";
  import Start from "./Start.svelte";
  import Tempo from "./Tempo.svelte";

  const { desk }: { desk: Desk } = $props();
  const w = $derived(preferences.words);
  const b = $derived(w.board);
</script>

<main id="settings">
  <DraftNotes draft={desk.draft} quiet={desk.holes > 0} />
  <div class="sides">
    <section aria-label={b.tempo}>
      <div class="titled"><h1>{b.tempo}</h1><Help page={HELP.tempo} about={b.tempo} /></div>
      <Tempo {desk} />
    </section>
    <div>
      <section aria-label={b.boot}>
        <div class="titled"><h1>{b.boot}</h1><Help page={HELP.boot} about={b.boot} /></div>
        <Start {desk} />
      </section>
      <section aria-label={w.panic}>
        <div class="titled"><h1>{w.panic}</h1><Help page={HELP.panic} about={w.panic} /></div>
        <Panic {desk} />
      </section>
      <section aria-label={w.stage.title}>
        <div class="titled"><h1>{w.stage.title}</h1><Help page={HELP.live} about={w.stage.title} /></div>
        <Live {desk} />
      </section>
    </div>
  </div>
  <div class="files">
    <FileText draft={desk.draft} file="setup.toml" named />
    <FileText draft={desk.draft} named />
  </div>
</main>

<style>
  main {
    padding: 20px 28px 28px;
  }

  .sides {
    display: grid;
    grid-template-columns: minmax(0, 1.5fr) minmax(0, 1fr);
    align-items: start;
    gap: 24px;
    max-width: 1300px;
  }

  .sides > div {
    display: grid;
    gap: 24px;
  }

  h1 {
    margin: 0 0 8px;
    font-size: 18px;
    line-height: 1.3;
  }

  .files {
    margin-top: 20px;
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 420px), 1fr));
    gap: 12px 24px;
  }

  /* What the cards share. */
  main :global {
    .box {
      padding: 16px 18px 20px;
      display: grid;
      gap: 18px;
      border-radius: 8px;
      background: var(--card);
      box-shadow: 0 1px 2px rgb(0 0 0 / 22%);
    }

    .box h2 {
      margin: 0;
      font-size: 17px;
      line-height: 1.3;
    }

    .box p {
      margin: 0;
    }

    .box label.tick {
      min-height: 44px;
      display: flex;
      align-items: center;
      gap: 10px;
    }

    .box .tick input {
      flex: none;
      width: 20px;
      height: 20px;
      margin: 0;
      accent-color: var(--ink);
    }
  }

  @media (max-width: 1079px) {
    .sides {
      grid-template-columns: minmax(0, 1fr);
    }
  }

  @media (max-width: 600px) {
    main {
      padding: 14px 16px 20px;
    }
  }
</style>
