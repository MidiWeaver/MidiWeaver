<!-- What MidiWeaver does when it starts. -->
<script lang="ts">
  import type { Desk } from "../lib/desk.svelte";
  import { preferences } from "../lib/prefs.svelte";
  import { sendsOf, setSends } from "../lib/scenes";
  import SendList from "../setup/SendList.svelte";

  const { desk }: { desk: Desk } = $props();
  const b = $derived(preferences.words.board);
  const setup = $derived(desk.draft.doc["setup.toml"]);
  const scenes = $derived(Object.keys(setup.scenes ?? {}));
</script>

<div class="box">
  <div>
    <h2 id="first">{b.first}</h2>
    {#if scenes.length}
      <div class="scenes" role="radiogroup" aria-labelledby="first">
        {#each scenes as scene (scene)}
          <label class="tick">
            <input
              type="radio"
              name="first"
              value={scene}
              checked={setup.start === scene}
              onchange={() => desk.draft.change((doc) => (doc["setup.toml"].start = scene))}
            />
            {scene}
          </label>
        {/each}
      </div>
      <label class="tick">
        <input
          type="checkbox"
          checked={setup.resume ?? false}
          onchange={({ currentTarget: { checked } }) =>
            desk.draft.change((doc) => {
              if (checked) doc["setup.toml"].resume = true;
              else delete doc["setup.toml"].resume;
            })}
        />
        {b.resume}
      </label>
      {#if setup.resume && setup.start}<p class="small">{b.resumeHelp(setup.start)}</p>{/if}
    {:else}
      <p>{b.noScene}</p>
    {/if}
  </div>
  <div>
    <h2>{b.prepare}</h2>
    <p class="small">{b.prepareHelp}</p>
    <SendList
      {desk}
      sends={sendsOf(setup, null)}
      onsends={(sends, gesture) =>
        desk.draft.change((doc) => setSends(doc, null, sends), gesture)}
    />
  </div>
</div>

<style>
  .scenes {
    display: flex;
    flex-wrap: wrap;
    gap: 0 24px;
    font-weight: 600;
  }
</style>
