<!-- All that one needs while playing: nothing here can break the setup. -->
<script lang="ts">
  import type { Snippet } from "svelte";
  import Icon from "../Icon.svelte";
  import LoadMeter from "../LoadMeter.svelte";
  import type { IconName } from "../lib/icons";
  import type { Link } from "../lib/link.svelte";
  import { preferences } from "../lib/prefs.svelte";
  import { launchOf } from "../lib/scenes";
  import { breakable, lateOnes, scenesOf, starter, tempoOf, unplugged } from "../lib/stage";
  import Hold from "./Hold.svelte";

  /** `children` are the problems that every page shows. */
  const { link, children }: { link: Link; children: Snippet } = $props();
  const w = $derived(preferences.words);
  const s = $derived(w.stage);
  const { config, engine, live, load } = $derived(link);
  const lock = $derived(link.stage?.switch ?? null);
  const scenes = $derived(scenesOf(engine, config));
  const tempo = $derived(tempoOf(config, live));
  const late = $derived(lateOnes(load, w).map(({ name }) => name));
  const by = $derived<IconName>(
    config && launchOf(config.files["setup.toml"]).one ? "selector" : "button",
  );

  /** How long something that has just been said stays there, in milliseconds. */
  const SAID = 2500;
  let isShort = $state(false);
  let isCalm = $state(false);
  let rest: ReturnType<typeof setTimeout> | undefined;
  $effect(() => () => clearTimeout(rest));

  function panic() {
    link.panic();
    isCalm = true;
    clearTimeout(rest);
    rest = setTimeout(() => (isCalm = false), SAID);
  }
</script>

{#snippet alert(icon: IconName, title: string, help: string)}
  <div class="alert" role="alert">
    <Icon name={icon} size={26} />
    <span><b>{title}</b>{help}</span>
  </div>
{/snippet}

<div class="stage">
  <header>
    <h1>{s.title}</h1>
    {#if tempo !== null}
      <span class="tempo" role="group" aria-label={w.board.tempo}>
        <b>{tempo.toLocaleString(preferences.language)}</b> bpm
      </span>
    {/if}
    {#if load}<LoadMeter {load} {config} />{/if}
    <div class="lock">
      {#if lock !== null}
        <span class="by"><Icon name="lock" size={20} />{s.lockedBy(lock)}</span>
        <span>{s.unlock}</span>
      {:else}
        <span role="status">{isShort ? s.tooShort : ""}</span>
        <Hold
          text={s.leave}
          disabled={!link.online}
          ondone={() => link.setStage(false)}
          onshort={() => (isShort = true)}
        />
      {/if}
    </div>
  </header>
  {@render children()}
  <main>
    {#each unplugged(engine, config) as device (device)}
      {@render alert("unplugged", s.gone(device), s.goneHelp)}
    {/each}
    {#if late.length}
      {@render alert("time", s.late(w.and(late), late.length > 1), s.lateHelp)}
    {/if}
    {#if scenes.length}
      <div class="scenes" role="group" aria-label={w.scenes}>
        {#each scenes as scene (scene)}
          {const isOn = $derived(scene === live?.scene)}
          {const from = $derived(starter(config, scene))}
          <button aria-pressed={isOn} disabled={!live} onclick={() => link.changeScene(scene)}>
            <b>{breakable(scene)}</b>
            <span>
              {#if isOn}
                <svg aria-hidden="true" width="11" height="12" viewBox="0 0 11 12">
                  <path d="M0 0L11 6L0 12Z" fill="currentColor" />
                </svg>
                {s.playing}
              {:else if from}
                <Icon name={by} size={18} />{from}
              {/if}
            </span>
          </button>
        {/each}
      </div>
    {:else}
      <p>{w.board.noScene}</p>
    {/if}
  </main>
  <footer>
    <span role="status">{isCalm ? s.calm : ""}</span>
    <button disabled={!live} onclick={panic}>{w.panic}</button>
  </footer>
</div>

<style>
  .stage {
    height: 100vh;
    height: 100dvh;
    display: flex;
    flex-direction: column;
  }

  header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 24px;
    padding: 12px 20px;
    background: var(--bar);
    color: var(--on-bar);
  }

  h1 {
    margin: 0;
    font-size: 22px;
    line-height: 1.2;
  }

  .tempo {
    color: var(--bar-2);
  }

  .tempo b {
    color: var(--on-bar);
    font-size: 22px;
    line-height: 1.2;
    font-variant-numeric: tabular-nums;
  }

  .lock {
    min-height: 48px;
    margin-left: auto;
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    align-items: center;
    gap: 4px 14px;
  }

  /* It takes no place until it says something. */
  [role="status"]:empty {
    position: absolute;
  }

  .by {
    display: flex;
    align-items: center;
    gap: 8px;
    font-weight: 600;
  }

  main {
    flex: 1;
    min-height: 0;
    padding: 16px 20px;
    display: flex;
    flex-direction: column;
    gap: 14px;
    overflow-y: auto;
  }

  .alert {
    flex: none;
    padding: 12px 18px;
    display: flex;
    align-items: center;
    gap: 14px;
    border-radius: 8px;
    background: var(--tint);
  }

  .alert b {
    display: block;
    font-size: 20px;
    line-height: 1.25;
  }

  .scenes {
    flex: 1 0 auto;
    display: grid;
    gap: 14px;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 300px), 1fr));
    grid-auto-rows: minmax(104px, 1fr);
  }

  .scenes button {
    min-width: 0;
    padding: 14px 18px;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    gap: 6px;
    border: 0;
    border-radius: 10px;
    background: var(--card);
    box-shadow: 0 1px 2px rgb(0 0 0 / 22%);
    text-align: left;
    touch-action: manipulation;
  }

  .scenes button[aria-pressed="true"] {
    background: var(--ink);
    color: var(--on-ink);
  }

  .scenes b {
    max-width: 100%;
    font-size: 40px;
    line-height: 1.1;
    overflow-wrap: anywhere;
  }

  .scenes span {
    min-height: 22px;
    display: flex;
    align-items: center;
    gap: 8px;
  }

  footer {
    padding: 0 20px 20px;
    display: flex;
    justify-content: flex-end;
    align-items: center;
    gap: 20px;
  }

  footer span {
    font-size: 18px;
    font-weight: 500;
  }

  footer button {
    min-width: 300px;
    min-height: 76px;
    border: 2px solid var(--bad);
    border-radius: 10px;
    background: var(--card);
    color: var(--bad);
    font-size: 26px;
    font-weight: 600;
    touch-action: manipulation;
  }

  @media (max-width: 700px) {
    header {
      padding: 10px 16px;
      gap: 8px 16px;
    }

    .lock {
      flex: 1 1 auto;
      min-height: 0;
      margin: 0;
      justify-content: flex-start;
    }

    .lock > :global(button) {
      flex: 1 1 auto;
    }

    main {
      padding: 12px 16px;
      gap: 10px;
    }

    .scenes {
      gap: 10px;
      grid-template-columns: repeat(2, minmax(0, 1fr));
      grid-auto-rows: minmax(92px, 1fr);
    }

    .scenes b {
      font-size: 25px;
    }

    .scenes span {
      font-size: 14px;
    }

    footer {
      padding: 0 16px 16px;
      flex-wrap: wrap;
      gap: 6px;
    }

    footer button {
      flex: 1 0 100%;
    }
  }
</style>
