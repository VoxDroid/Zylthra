<script lang="ts">
  import { BLENDER_ICONS, type IconName } from "../icons/blenderIcons";

  let {
    name,
    size = 16,
    strokeWidth = 1.75,
    class: className = "",
  }: {
    name: IconName;
    size?: number;
    strokeWidth?: number;
    class?: string;
  } = $props();

  let spec = $derived(BLENDER_ICONS[name] ?? BLENDER_ICONS.schema);
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width={strokeWidth}
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
  class={className}
>
  {#each spec.paths as d}
    <path {d} />
  {/each}
  {#each spec.circles as c}
    {#if c.r <= 1.2}
      <circle cx={c.cx} cy={c.cy} r={c.r} fill="currentColor" stroke="none" />
    {:else}
      <circle cx={c.cx} cy={c.cy} r={c.r} />
    {/if}
  {/each}
</svg>
