<!-- The name of a new scene, and what it begins with. -->
<script lang="ts">
  import type { Board } from "../lib/board.svelte";
  import { cleanName } from "../lib/doc";
  import { preferences } from "../lib/prefs.svelte";
  import { addScene, isSceneFree } from "../lib/scenes";

  const { board, onclose }: { board: Board; onclose: () => void } = $props();
  const w = $derived(preferences.words);
  const b = $derived(w.board);
  let name = $state("");
  let from = $state("");
  const isTaken = $derived(
    name !== "" && !isSceneFree(board.desk.draft.doc["setup.toml"], name),
  );

  function make(event: SubmitEvent) {
    event.preventDefault();
    if (!name || isTaken) return;
    board.change((doc) => addScene(doc, name, from || null));
    board.look(name);
    board.isOpen = true;
    onclose();
  }
  const focus = (input: HTMLInputElement) => input.focus();
</script>

<form onsubmit={make}>
  <label class="field">
    {b.sceneName}
    <input
      {@attach focus}
      value={name}
      oninput={({ currentTarget }) =>
        (name = currentTarget.value = cleanName(currentTarget.value))}
      spellcheck="false"
      autocapitalize="off"
      autocomplete="off"
      aria-invalid={isTaken}
    />
  </label>
  {#if board.scenes.length}
    <label class="field">
      {b.startsWith}
      <select bind:value={from}>
        <option value="">{b.emptyScene}</option>
        {#each board.scenes as scene (scene)}<option value={scene}>{b.copyOf(scene)}</option>{/each}
      </select>
    </label>
  {/if}
  <button class="main" disabled={!name || isTaken}>{b.make}</button>
  <button type="button" class="plain" onclick={onclose}>{w.devices.cancel}</button>
  {#if isTaken}<p role="alert">{w.devices.taken}</p>{/if}
</form>

<style>
  form {
    margin-top: 14px;
    padding: 14px 18px 18px;
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    gap: 8px 12px;
    border-radius: 8px;
    background: var(--side);
    box-shadow: 0 1px 2px rgb(0 0 0 / 22%);
  }

  p {
    width: 100%;
    margin: 0;
    font-weight: 500;
    color: var(--bad);
  }
</style>
