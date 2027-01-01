<!-- The buttons of a group, and the position that each one picks. -->
<script lang="ts">
  import Help from "../Help.svelte";
  import NameField from "../devices/NameField.svelte";
  import type { Board } from "../lib/board.svelte";
  import { choicesOf, isFree, usesOf } from "../lib/doc";
  import { HELP } from "../lib/help";
  import { preferences } from "../lib/prefs.svelte";
  import { addButton, buttonsOf, dropGroup, renameGroup } from "../lib/routes";
  import PickButton from "./PickButton.svelte";

  const { board, name }: { board: Board; name: string } = $props();
  const w = $derived(preferences.words);
  const b = $derived(w.board);
  const { doc } = $derived(board.desk.draft);
  const { config } = $derived(board);
  const buttons = $derived(Object.entries(doc["setup.toml"].selectors?.[name] ?? {}));
  const choices = $derived(config ? choicesOf(doc, name, config) : { names: [], size: 0 });
  /** Without anything to tell, a few more than those in use. */
  const size = $derived(
    Math.max(choices.size || 8, ...buttons.map(([, position]) => Math.min(127, position) + 1)),
  );
  const left = $derived(
    buttonsOf(doc).filter((name) => !buttons.some(([button]) => button === name)),
  );
  /** The routes that cannot do without it. */
  const held = $derived(
    config ? usesOf(doc, name, "inputs", config).filter(({ holds }) => holds).length : 0,
  );
  let isAsking = $state(false);

  const said = (position: number) =>
    choices.names[position] === undefined
      ? `${position}`
      : `${choices.names[position]} (${position})`;
  const change = (make: (buttons: Record<string, number>) => void) =>
    board.change((doc) => {
      const all = doc["setup.toml"].selectors?.[name];
      if (all) make(all);
    });
  function drop() {
    if (held && !isAsking) return void (isAsking = true);
    if (config) board.change((doc) => dropGroup(doc, name, config));
    board.rest();
  }
</script>

<div class="editor">
  {#each buttons as [button, position] (button)}
    <div class="one">
      <span>{button}</span>
      <select
        class="entry"
        aria-label={b.positionOf(button)}
        value={position}
        onchange={({ currentTarget }) =>
          change((all) => (all[button] = Number(currentTarget.value)))}
      >
        {#each { length: size }, at}<option value={at}>{said(at)}</option>{/each}
      </select>
      <button
        class="out"
        aria-label={b.takeOut(button)}
        title={b.takeOut(button)}
        onclick={() => change((all) => delete all[button])}
      >
        <svg aria-hidden="true" width="14" height="14" viewBox="0 0 14 14">
          <path d="M2 2L12 12M12 2L2 12" />
        </svg>
      </button>
    </div>
  {:else}
    <p class="wrong">{b.noButtonYet}</p>
  {/each}
  {#if left.length}
    <div>
      <b>{b.addButton}</b>
      <PickButton
        desk={board.desk}
        label={b.addButton}
        value={null}
        options={left}
        none={b.pick}
        onpick={(button) =>
          button && board.change((doc) => addButton(doc, name, button, choices.size))}
      />
    </div>
  {/if}
  <NameField
    {name}
    isTaken={(typed) => !isFree(doc, typed, "inputs")}
    onname={(to) => {
      if (config) board.change((doc) => renameGroup(doc, name, to, config));
      board.choice.choose(`s:${to}`);
    }}
  />
  <div>
    <div class="titled">
      <button class="danger" onclick={drop}>{b.dropGroup}</button>
      <Help page={HELP.buttons} about={name} />
    </div>
    {#if isAsking && held}<p role="alert">{b.dropGroupWith(held)}</p>{/if}
  </div>
</div>

<style>
  .editor {
    padding: 10px 18px;
    display: grid;
    gap: 12px;
  }

  .one {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr) 36px;
    align-items: center;
    gap: 6px;
    overflow-wrap: anywhere;
  }

  .one + .one {
    margin-top: -6px;
  }

  select {
    width: 100%;
    font-weight: 500;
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

  p {
    margin: 4px 0 0;
  }

  .wrong {
    font-weight: 500;
    color: var(--bad);
  }
</style>
