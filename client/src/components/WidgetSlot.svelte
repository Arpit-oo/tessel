<!--
  Widget seam. Task 11 replaces this component with the real widgets; it receives the tile and its
  widget config and nothing else, so the swap is local.
-->
<script lang="ts">
  import type { TileView, WidgetKind } from '../lib/protocol';
  import { ui, type IconNode } from '../lib/icons';
  import Icon from './Icon.svelte';

  let { tile, widget }: { tile: TileView; widget: WidgetKind } = $props();

  const META: Record<WidgetKind['kind'], { icon: IconNode; name: string }> = {
    now_playing: { icon: ui.Music, name: 'Now playing' },
    flip_clock: { icon: ui.Clock, name: 'Flip clock' },
    visualizer: { icon: ui.AudioLines, name: 'Visualizer' },
    volume: { icon: ui.Volume2, name: 'Volume' },
    gauge: { icon: ui.Gauge, name: 'Gauge' },
    timer: { icon: ui.Timer, name: 'Timer' },
  };
  const meta = $derived(META[widget.kind] ?? { icon: ui.Square, name: widget.kind });
  const detail = $derived(
    widget.kind === 'gauge' ? widget.metric.replace('_', ' ')
    : widget.kind === 'timer' ? `${widget.minutes} min`
    : widget.kind === 'visualizer' ? widget.style
    : null,
  );
</script>

<div class="slot" data-kind={widget.kind} title={tile.label ?? meta.name}>
  <div class="glyph"><Icon node={meta.icon} size="100%" stroke={1.6} /></div>
  <div class="name">{meta.name}</div>
  {#if detail}<div class="detail">{detail}</div>{/if}
</div>

<style>
  .slot {
    position: absolute;
    inset: 0;
    display: grid;
    place-content: center;
    justify-items: center;
    gap: 4cqmin;
    color: var(--faint);
    background:
      repeating-linear-gradient(135deg, rgb(255 255 255 / 0.018) 0 6px, transparent 6px 12px);
  }
  .glyph { width: clamp(18px, 22cqmin, 44px); aspect-ratio: 1; color: var(--muted); opacity: 0.75; }
  .name {
    font-size: clamp(10px, 9cqmin, 13px);
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
  }
  .detail { font-size: clamp(9px, 7.5cqmin, 12px); text-transform: uppercase; letter-spacing: 0.06em; opacity: 0.7; }
</style>
