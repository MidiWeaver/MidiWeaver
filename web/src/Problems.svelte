<script lang="ts">
  import type { Problem } from "./lib/config";
  import { placeText } from "./lib/face";
  import { preferences } from "./lib/prefs.svelte";

  interface Props {
    title: string;
    help?: string;
    problems: Problem[];
  }
  const { title, help, problems }: Props = $props();
  const w = $derived(preferences.words);
</script>

<section aria-label={title}>
  <h2>{title}</h2>
  {#if help}<p>{help}</p>{/if}
  <ul>
    {#each problems as problem, place (place)}
      <li>
        <a href={`#files/${problem.file}`}>{placeText(problem.file, problem.line, w)}</a>
        <span>{problem.reason}</span>
      </li>
    {/each}
  </ul>
</section>

<style>
  section {
    margin: 20px 28px;
    padding: 18px 22px;
    border-radius: 8px;
    background: var(--card);
    box-shadow: 0 1px 2px rgb(0 0 0 / 22%);
  }

  h2 {
    margin: 0;
    font-size: 18px;
    line-height: 1.2;
  }

  p {
    margin: 4px 0 0;
  }

  ul {
    list-style: none;
    margin: 10px 0 0;
    padding: 0;
  }

  li {
    padding: 8px 0;
    display: flex;
    flex-wrap: wrap;
    gap: 0 12px;
  }

  li a {
    flex: none;
    color: inherit;
    text-underline-offset: 3px;
    font-weight: 600;
  }

  span {
    /* The engine writes the lines of a list one under the other. */
    white-space: pre-line;
    overflow-wrap: anywhere;
  }

  @media (max-width: 600px) {
    section {
      margin: 16px;
    }
  }
</style>
