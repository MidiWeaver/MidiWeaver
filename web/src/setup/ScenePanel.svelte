<!-- What starts a scene, what it sends, and the scene itself. -->
<script lang="ts">
  import NameField from "../devices/NameField.svelte";
  import Help from "../Help.svelte";
  import type { Board } from "../lib/board.svelte";
  import { HELP } from "../lib/help";
  import { preferences } from "../lib/prefs.svelte";
  import { buttonsOf, controlsGiving } from "../lib/routes";
  import {
    dropScene,
    isSceneFree,
    launchOf,
    leftBy,
    renameScene,
    sendToo,
    sendsOf,
    setButton,
    setOne,
    setPicker,
    setSends,
  } from "../lib/scenes";
  import PickButton from "./PickButton.svelte";
  import SendList from "./SendList.svelte";

  const { board, scene }: { board: Board; scene: string } = $props();
  const w = $derived(preferences.words);
  const b = $derived(w.board);
  const { doc } = $derived(board.desk.draft);
  const setup = $derived(doc["setup.toml"]);
  const launch = $derived(launchOf(setup));
  const scenes = $derived(Object.keys(setup.scenes ?? {}));
  const sends = $derived(sendsOf(setup, scene));
  const left = $derived(leftBy(setup, scene));
  const routes = $derived(setup.scenes?.[scene]?.routes?.length ?? 0);
  const isEmpty = $derived(!routes && !sends.length);
  const pickers = $derived(controlsGiving(doc, "selector"));
  /** The scene that a button already starts. */
  const note = (button: string) => {
    if (launch.one) return "";
    const [other] = Object.entries(launch.of).find(([, by]) => by === button) ?? [];
    return other && other !== scene ? ` (${w.starts(other)})` : "";
  };
  const setScenes = (scenes: string[]) => board.change((doc) => setPicker(doc, { scenes }));
</script>

<section class="panel" aria-label={b.sceneSettings(scene)}>
  <div>
    <div class="titled">
      <h2>{b.startsIt}</h2>
      <Help page={HELP.scene} about={b.startsIt} />
    </div>
    <div class="segments" role="group" aria-label={b.startsIt}>
      <button aria-pressed={!launch.one} onclick={() => board.change((doc) => setOne(doc, false))}>
        {b.oneEach}
      </button>
      <button aria-pressed={launch.one} onclick={() => board.change((doc) => setOne(doc, true))}>
        {b.oneForAll}
      </button>
    </div>
    {#if launch.one}
      <label class="field">
        {b.picker}
        <select
          value={launch.from}
          onchange={({ currentTarget }) =>
            board.change((doc) => setPicker(doc, { from: currentTarget.value }))}
        >
          <option value="" disabled>{b.pick}</option>
          {#each pickers as name (name)}<option value={name}>{name}</option>{/each}
        </select>
      </label>
      {#if !pickers.length}<p class="wrong">{b.noPicker}</p>{/if}
      {#each launch.scenes as name, at (at)}
        <div class={["position", { here: name === scene }]}>
          <span>{b.position(at)}</span>
          <select
            class="entry"
            aria-label={b.position(at)}
            value={name}
            onchange={({ currentTarget }) =>
              setScenes(launch.scenes.with(at, currentTarget.value))}
          >
            {#each scenes as name (name)}<option value={name}>{name}</option>{/each}
          </select>
          {#if launch.scenes.length > 2}
            <button
              class="out"
              aria-label={b.takeOut(b.position(at))}
              title={b.takeOut(b.position(at))}
              onclick={() => setScenes(launch.scenes.toSpliced(at, 1))}
            >
              <svg aria-hidden="true" width="14" height="14" viewBox="0 0 14 14">
                <path d="M2 2L12 12M12 2L2 12" />
              </svg>
            </button>
          {/if}
        </div>
      {/each}
      <button class="quiet" onclick={() => setScenes([...launch.scenes, scene])}>
        {b.addPosition}
      </button>
    {:else}
      <PickButton
        desk={board.desk}
        label={b.startsIt}
        value={launch.of[scene] ?? null}
        options={buttonsOf(doc)}
        none={b.noButton}
        {note}
        onpick={(button) => board.change((doc) => setButton(doc, scene, button))}
      />
    {/if}
  </div>
  <div>
    <h2>{b.itSends}</h2>
    <p class="small">{b.itSendsHelp}</p>
    <SendList
      desk={board.desk}
      {sends}
      onsends={(sends, gesture) => board.change((doc) => setSends(doc, scene, sends), gesture)}
    />
    {#if left.length}
      <div class="left">
        <b>{b.elsewhere}</b>
        <p class="small">{b.elsewhereHelp}</p>
        {#each left as each (`${each.to} ${each.channel} ${each.cc}`)}
          {const what = $derived(
            each.cc === null ? w.messages.program : `CC ${each.cc}`,
          )}
          <div class="other">
            <span>
              <b>{what}</b>
              {each.to}, {w.channel(each.channel)}, {b.changedBy(w.and(each.by))}
            </span>
            <button
              class="plain"
              aria-label="{b.addHere} {what}"
              onclick={() => board.change((doc) => sendToo(doc, scene, each))}>{b.addHere}</button
            >
          </div>
        {/each}
      </div>
    {/if}
    <p class="small">{b.forAll} <a href="#settings">{b.settings}</a></p>
  </div>
  <div>
    <h2>{b.theScene}</h2>
    {#if isEmpty}<p class="wrong">{b.empty}</p>{/if}
    <NameField
      name={scene}
      label={b.sceneName}
      isTaken={(typed) => !isSceneFree(setup, typed)}
      onname={(to) => {
        board.change((doc) => renameScene(doc, scene, to));
        board.look(to);
      }}
    />
    {#if setup.start === scene}
      <p>{b.isFirst}</p>
    {:else}
      <button
        class="plain"
        onclick={() => board.change((doc) => (doc["setup.toml"].start = scene))}
        >{b.makeFirst}</button
      >
    {/if}
    <div>
      <button
        class="danger"
        onclick={() => {
          board.change((doc) => dropScene(doc, scene));
          board.isOpen = false;
          board.rest();
        }}>{b.dropScene}</button
      >
      {#if !isEmpty}<p class="small">{b.dropSceneWith(b.routeCount(routes), b.sendCount(sends.length))}</p>{/if}
    </div>
  </div>
</section>

<style>
  .panel {
    max-width: 1500px;
    margin-top: 14px;
    padding: 16px 18px 20px;
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 280px), 1fr));
    gap: 24px 32px;
    border-radius: 8px;
    background: var(--side);
    box-shadow: 0 1px 2px rgb(0 0 0 / 22%);
  }

  .panel > div {
    display: grid;
    align-content: start;
    justify-items: start;
    gap: 10px;
  }

  .segments,
  .field,
  .position,
  .left {
    width: 100%;
  }

  h2 {
    margin: 0;
    font-size: 18px;
    line-height: 1.3;
  }

  p {
    margin: 0;
  }

  h2 + .small {
    margin-top: -8px;
  }

  .position {
    padding: 4px 4px 4px 10px;
    display: grid;
    grid-template-columns: 90px minmax(0, 1fr) 44px;
    align-items: center;
    gap: 8px;
    border-radius: 6px;
  }

  .here {
    background: var(--tint);
  }

  .position + .position {
    margin-top: -6px;
  }

  .position select {
    width: 100%;
  }

  .out {
    height: 44px;
    padding: 0;
    display: grid;
    place-items: center;
    border: 0;
    background: transparent;
  }

  svg {
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
    stroke-linecap: round;
  }

  .left {
    padding: 12px 14px;
    border-radius: 6px;
    background: var(--card);
  }

  .other {
    margin-top: 8px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .other button {
    flex: none;
  }

  .wrong {
    font-weight: 500;
    color: var(--bad);
  }

  a {
    color: inherit;
  }
</style>
