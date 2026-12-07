<script lang="ts">
  import { loadIcon, svgBody, ui, type IconNode } from '../lib/icons';

  let { node = null, name = null, size = 24, stroke = 2 }: {
    node?: IconNode | null;
    name?: string | null;
    size?: number | string;
    stroke?: number;
  } = $props();

  let loaded = $state<IconNode | null>(null);
  $effect(() => {
    const n = name;
    loaded = null;
    if (!node && n) void loadIcon(n).then((r) => { if (name === n) loaded = r ?? ui.Square; });
  });
  const body = $derived(svgBody(node ?? loaded ?? []));
</script>

<svg
  class="icon"
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width={stroke}
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true">{@html body}</svg>

<style>
  .icon { display: block; flex: none; }
</style>
