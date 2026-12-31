<script lang="ts">
  interface Props {
    /** 1 is shown as 100. */
    value: number;
    label: string;
    onvalue: (value: number) => void;
  }
  const { value, label, onvalue }: Props = $props();
  const shown = $derived(Number((value * 100).toFixed(1)));

  function finish(event: Event & { currentTarget: HTMLInputElement }) {
    const typed = event.currentTarget.valueAsNumber;
    if (Number.isFinite(typed)) onvalue(Number((typed / 100).toFixed(4)));
    else event.currentTarget.value = `${shown}`;
  }
</script>

<span>
  <input
    class="entry"
    type="number"
    step="any"
    value={shown}
    aria-label={label}
    onchange={finish}
  />
  %
</span>

<style>
  span {
    flex: none;
  }
</style>
