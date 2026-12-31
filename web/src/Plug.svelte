<script lang="ts">
  import type { Kind } from "./lib/config";

  interface Props {
    /** The cables find it by this name. */
    id: string;
    kind: Kind | "note";
    right?: boolean;
    square?: boolean;
    /** Something goes through it now. */
    on?: boolean;
    /** Begins a link from here. */
    ondrag?: (event: PointerEvent) => void;
  }
  const { id, kind, right = false, square = false, on = false, ondrag }: Props = $props();
</script>

<span
  class={["plug", { right, square, on }]}
  data-plug={id}
  aria-hidden="true"
  style:--color="var(--{kind})"
>
  {#if ondrag}<span class="grab" role="presentation" onpointerdown={ondrag}></span>{/if}
</span>

<style>
  /* Larger than what one sees. */
  .grab {
    position: absolute;
    inset: -13px;
    border-radius: 50%;
    cursor: crosshair;
    pointer-events: auto;
    touch-action: none;
  }

  .plug {
    position: absolute;
    left: -7px;
    top: calc(50% - 7px);
    width: 14px;
    height: 14px;
    border: 3px solid var(--color);
    border-radius: 7px;
    background: var(--card);
    pointer-events: none;
    z-index: 2;
  }

  .right {
    left: auto;
    right: -7px;
  }

  .square {
    border-radius: 2px;
  }

  .on {
    background: var(--color);
  }

  @media (max-width: 1079px) {
    .plug {
      display: none;
    }
  }
</style>
