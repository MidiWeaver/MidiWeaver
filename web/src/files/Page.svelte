<!-- The files as they are written, for what the other pages cannot do. -->
<script lang="ts">
  import DraftNotes from "../DraftNotes.svelte";
  import type { Problem } from "../lib/config";
  import type { Desk } from "../lib/desk.svelte";
  import type { File } from "../lib/draft.svelte";
  import { placeText } from "../lib/face";
  import { preferences } from "../lib/prefs.svelte";

  const { desk, file }: { desk: Desk; file: File } = $props();
  const { draft, link } = $derived(desk);
  const w = $derived(preferences.words);
  const f = $derived(w.files);

  const disk = $derived(link.texts);
  $effect(() => {
    // Someone may have changed no more than a comment.
    void [link.config, link.errors, link.online, draft.outdated];
    void link.readTexts();
  });

  const files = $derived.by(() => {
    const patches = new Set([...Object.keys(disk ?? {}), ...Object.keys(draft.doc)]);
    for (const name of ["hardware.toml", "setup.toml"]) patches.delete(name);
    const all = ["hardware.toml", "setup.toml", ...[...patches].sort()] as File[];
    return all.filter((name) => !draft.isRemoved(name));
  });

  /** What the draft makes of the file, if nobody has written it. */
  let made = $state.raw<{ file: File; text: string } | null>(null);
  const typed = $derived(draft.typed(file));
  const isMade = $derived(typed === null && draft.changed.includes(file));
  $effect(() => {
    void draft.doc;
    if (!isMade) return;
    let isLast = true;
    const name = file;
    void draft.written(name).then((text) => {
      if (isLast) made = { file: name, text };
    });
    return () => (isLast = false);
  });
  const text = $derived.by(() => {
    if (typed !== null) return typed;
    if (isMade) return made?.file === file ? made.text : null;
    return disk && (disk[file] ?? "");
  });

  /** Those of the draft, or of the files if nothing has changed. */
  const problems = $derived(draft.changed.length ? draft.errors : link.errors);
  const [here, elsewhere] = $derived([
    problems.filter((problem) => problem.file === file),
    problems.filter((problem) => problem.file !== file),
  ]);
  const wrong = $derived(here.flatMap(({ line }) => line ?? []));
  const isWrong = (name: File) => problems.some((problem) => problem.file === name);
  const hash = (name: string) => `#files/${name}`;

  let editor = $state<{ show: (line: number) => void }>();
</script>

{#snippet problem({ file: name, line, reason }: Problem)}
  <b>{placeText(name, line, w)}</b> <span>{reason}</span>
{/snippet}

<main>
  <nav aria-label={f.title}>
    {#each files as name (name)}
      <a href={hash(name)} aria-current={name === file ? "page" : undefined}>
        <span>{name}</span>
        {#if isWrong(name)}<em class="bad">{f.wrong}</em>
        {:else if draft.changed.includes(name)}<em>{f.changed}</em>{/if}
      </a>
    {/each}
  </nav>
  <select
    class="entry"
    aria-label={f.title}
    value={file}
    onchange={({ currentTarget }) => (location.hash = hash(currentTarget.value))}
  >
    {#each files as name (name)}
      <option value={name}>
        {name}{isWrong(name) ? `, ${f.wrong}` : draft.changed.includes(name) ? `, ${f.changed}` : ""}
      </option>
    {/each}
  </select>
  <div class="body">
    <DraftNotes {draft} quiet />
    {#if !files.includes(file)}
      <p>{f.gone}</p>
    {:else}
      {#if problems.length}
        <ul aria-label={w.devices.cannotApply} role="alert">
          {#each here as each, place (place)}
            <li>
              {#if each.line === null}{@render problem(each)}
              {:else}
                <button onclick={() => editor?.show(each.line ?? 1)}>{@render problem(each)}</button>
              {/if}
            </li>
          {/each}
          {#each elsewhere as each, place (place)}
            <li><a href={hash(each.file)}>{@render problem(each)}</a></li>
          {/each}
        </ul>
      {/if}
      {#if text === null}
        <p>{w.waiting}</p>
      {:else}
        {#await import("./Editor.svelte")}
          <p>{w.waiting}</p>
        {:then { default: Editor }}
          {#key file}
            <Editor
              bind:this={editor}
              label={file}
              {text}
              {wrong}
              onedit={(text) => draft.write(file, text, disk?.[file] ?? null)}
            />
          {/key}
        {:catch}
          <p>{w.offline}</p>
        {/await}
      {/if}
      <p class="small">{f.help}</p>
    {/if}
  </div>
</main>

<style>
  main {
    display: grid;
    grid-template-columns: 260px minmax(0, 1fr);
    align-items: start;
    gap: 24px;
    padding: 20px 28px 28px;
  }

  nav {
    display: grid;
    gap: 2px;
  }

  nav a {
    min-height: 44px;
    padding: 8px 12px;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0 10px;
    border-radius: 6px;
    color: inherit;
    text-decoration: none;
    overflow-wrap: anywhere;
  }

  nav a[aria-current] {
    background: var(--ink);
    color: var(--on-ink);
  }

  em {
    margin-left: auto;
    font-size: 14px;
    font-style: normal;
  }

  a:not([aria-current]) .bad {
    color: var(--bad);
  }

  select {
    display: none;
  }

  ul {
    list-style: none;
    margin: 0 0 14px;
    padding: 6px 18px;
    border-radius: 8px;
    background: var(--tint);
  }

  li {
    padding: 8px 0;
  }

  li button {
    width: 100%;
    min-height: 0;
    padding: 0;
    border: 0;
    background: none;
    text-align: left;
    cursor: pointer;
  }

  li b {
    text-decoration: underline;
    text-underline-offset: 3px;
  }

  li a {
    color: inherit;
    text-decoration: none;
  }

  li span {
    white-space: pre-line;
    overflow-wrap: anywhere;
  }

  p {
    margin: 12px 0 0;
  }

  @media (max-width: 1079px) {
    main {
      grid-template-columns: minmax(0, 1fr);
      gap: 14px;
      padding: 14px 16px 20px;
    }

    nav {
      display: none;
    }

    select {
      width: 100%;
      display: block;
    }
  }
</style>
