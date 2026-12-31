<script lang="ts">
  import { FASTEST, SLOWEST, isTempo } from "../lib/clock";

  interface Props {
    label: string;
    value: number;
    onvalue: (bpm: number) => void;
  }
  const { label, value, onvalue }: Props = $props();
</script>

<label>
  {label}
  <span>
    <input
      class="entry"
      type="number"
      min={SLOWEST}
      max={FASTEST}
      step="any"
      {value}
      onchange={({ currentTarget }) => {
        if (isTempo(currentTarget.valueAsNumber)) onvalue(currentTarget.valueAsNumber);
        else currentTarget.value = `${value}`;
      }}
    />
    bpm
  </span>
</label>

<style>
  label {
    font-weight: 500;
  }

  span {
    margin-top: 4px;
    display: flex;
    align-items: center;
    gap: 8px;
    font-weight: 400;
  }
</style>
