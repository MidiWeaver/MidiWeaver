<script lang="ts">
  import { ICONS, type IconName } from "./lib/icons";

  interface Props {
    name: IconName;
    color?: string;
    size?: number;
  }
  const { name, color = "currentColor", size = 22 }: Props = $props();
</script>

<svg aria-hidden="true" width={size} height={size} viewBox="0 0 24 24" stroke={color}>
  <path d={ICONS[name]} />
</svg>

<style>
  svg {
    flex: none;
    fill: none;
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
</style>
