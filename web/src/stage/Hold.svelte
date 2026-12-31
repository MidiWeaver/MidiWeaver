<!-- A button that a finger cannot press by mistake. -->
<script lang="ts">
  import Icon from "../Icon.svelte";

  interface Props {
    text: string;
    disabled: boolean;
    ondone: () => void;
    /** It has been released too early. */
    onshort: () => void;
  }
  const { text, disabled, ondone, onshort }: Props = $props();
  /** In milliseconds. */
  const LONG = 1000;
  let timer = $state<ReturnType<typeof setTimeout>>();

  function begin() {
    if (timer !== undefined || disabled) return;
    timer = setTimeout(() => {
      timer = undefined;
      ondone();
    }, LONG);
  }
  function end() {
    if (timer === undefined) return;
    clearTimeout(timer);
    timer = undefined;
    onshort();
  }
  $effect(() => () => clearTimeout(timer));
  const isKey = ({ key }: KeyboardEvent) => key === " " || key === "Enter";
</script>

<button
  {disabled}
  class={{ held: timer !== undefined }}
  style:--long="{LONG}ms"
  onpointerdown={(event) => event.button === 0 && begin()}
  onpointerup={end}
  onpointerleave={end}
  onpointercancel={end}
  onkeydown={(event) => {
    if (!isKey(event)) return;
    event.preventDefault();
    if (!event.repeat) begin();
  }}
  onkeyup={(event) => isKey(event) && end()}
  onblur={end}
  oncontextmenu={(event) => event.preventDefault()}
>
  <span class="fill"></span>
  <span class="text"><Icon name="lock" size={20} />{text}</span>
</button>

<style>
  button {
    position: relative;
    min-height: 48px;
    padding: 0 16px;
    overflow: hidden;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: transparent;
    touch-action: none;
    user-select: none;
    -webkit-user-select: none;
  }

  .fill {
    position: absolute;
    inset: 0;
    background: var(--load-3);
    transform: scaleX(0);
    transform-origin: left;
  }

  .held .fill {
    transform: none;
    transition: transform var(--long) linear;
  }

  .text {
    position: relative;
    display: flex;
    justify-content: center;
    align-items: center;
    gap: 8px;
    white-space: nowrap;
  }
</style>
