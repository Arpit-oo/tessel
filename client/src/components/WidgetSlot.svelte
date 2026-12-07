<!-- Renders a tile's widget. Data comes from the live store (keyed by tile id), not the snapshot. -->
<script lang="ts">
  import type { ClientMsg, TileView, WidgetKind } from '../lib/protocol';
  import FlipClock from '../widgets/FlipClock.svelte';
  import Gauge from '../widgets/Gauge.svelte';
  import NowPlaying from '../widgets/NowPlaying.svelte';
  import Timer from '../widgets/Timer.svelte';
  import Visualizer from '../widgets/Visualizer.svelte';
  import Volume from '../widgets/Volume.svelte';

  let { tile, widget, send, activeSub = null, flashes = {} }: {
    tile: TileView;
    widget: WidgetKind;
    send: (m: ClientMsg) => void;
    /** Sub-target (`prev`, `mute`, ...) currently under the finger. */
    activeSub?: string | null;
    flashes?: Record<string, number>;
  } = $props();
</script>

{#if widget.kind === 'flip_clock'}
  <FlipClock seconds={widget.seconds} h24={widget.h24} />
{:else if widget.kind === 'now_playing'}
  <NowPlaying id={tile.id} {activeSub} {flashes} />
{:else if widget.kind === 'visualizer'}
  <Visualizer style={widget.style} />
{:else if widget.kind === 'volume'}
  <Volume id={tile.id} {send} {activeSub} />
{:else if widget.kind === 'gauge'}
  <Gauge id={tile.id} metric={widget.metric} />
{:else if widget.kind === 'timer'}
  <Timer id={tile.id} minutes={widget.minutes} />
{/if}
