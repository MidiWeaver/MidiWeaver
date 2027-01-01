<!-- A link to what the documentation says of something, in another tab: what is
  not applied yet stays here. -->
<script lang="ts">
  import { address } from "./lib/help";
  import { preferences } from "./lib/prefs.svelte";

  interface Props {
    page: string;
    /** What it is about, as the page shows it beside the link. */
    about: string;
  }
  const { page, about }: Props = $props();
  const w = $derived(preferences.words);
</script>

<a
  class="help"
  href={address(page)}
  target="_blank"
  rel="noreferrer"
  title={w.helpTitle}
  aria-label={w.helpOn(about)}>{w.help}</a
>

<style>
  a {
    flex: none;
    /* Large enough for a finger, without moving what is around. */
    margin: -12px 0 -12px auto;
    padding: 12px 0 12px 12px;
    font-size: 15px;
    font-weight: 400;
    line-height: 20px;
    color: var(--ink-2);
    text-underline-offset: 3px;
  }
</style>
