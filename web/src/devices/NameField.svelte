<script lang="ts">
  import { cleanName } from "../lib/doc";
  import { preferences } from "../lib/prefs.svelte";

  interface Props {
    name: string;
    /** Whether something else already has this name. */
    isTaken: (name: string) => boolean;
    /** Once it is complete and nothing else has it. */
    onname: (name: string) => void;
    /** Each letter counts, instead of the end of the typing. */
    eager?: boolean;
    label?: string;
  }
  const { name, isTaken, onname, eager = false, label }: Props = $props();
  const w = $derived(preferences.words.devices);
  let typed = $derived(name);
  const taken = $derived(typed !== name && isTaken(typed));

  function type(event: Event & { currentTarget: HTMLInputElement }) {
    typed = event.currentTarget.value = cleanName(event.currentTarget.value);
    if (eager) onname(typed);
  }
  function finish() {
    if (typed && typed !== name && !taken) onname(typed);
    else if (!eager) typed = name;
  }
</script>

<label class="field">
  {label ?? w.name}
  <input
    value={typed}
    oninput={type}
    onblur={finish}
    onkeydown={(event) => event.key === "Enter" && finish()}
    spellcheck="false"
    autocapitalize="off"
    autocomplete="off"
    aria-invalid={taken}
  />
</label>
{#if taken}<p class="wrong" role="alert">{w.taken}</p>{/if}

<style>
  input {
    font-weight: 600;
  }

  .wrong {
    margin: 4px 0 0;
    color: var(--bad);
    font-weight: 500;
  }
</style>
