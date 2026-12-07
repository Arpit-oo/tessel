<!-- One deck tile. Gestures are handled by the Deck (one tracker for the whole grid); this only renders. -->
<script lang="ts">
  import { live } from '../lib/live.svelte';
  import type { ClientMsg, TileView } from '../lib/protocol';
  import HoldRing from './HoldRing.svelte';
  import Icon from './Icon.svelte';
  import WidgetSlot from './WidgetSlot.svelte';

  let { tile, pressed = false, flash = 0, index = 0, holdMs = 800, send, activeSub = null, flashes = {} }: {
    tile: TileView;
    pressed?: boolean;
    /** Bumped each time this tile fires: replays the fire flash. */
    flash?: number;
    /** Entrance stagger order. */
    index?: number;
    holdMs?: number;
    send: (m: ClientMsg) => void;
    /** Widget sub-target under the finger (`next`, `mute`, ...). */
    activeSub?: string | null;
    /** Fire counters by press id, for widget sub-target flashes. */
    flashes?: Record<string, number>;
  } = $props();

  /** Music tiles glow in the album art's colour. */
  const tint = $derived(
    tile.widget?.kind === 'now_playing' || tile.widget?.kind === 'visualizer' ? live.tint : null,
  );

  const interactive = $derived(tile.has.tap || tile.has.long || tile.has.double || tile.has.hold);
  const holdOnly = $derived(tile.has.hold && !tile.has.tap && !tile.has.long && !tile.has.double);
  const styleBg = $derived(tile.style?.bg ?? null);
  const styleFg = $derived(tile.style?.fg ?? null);
</script>

<div
  class="tile"
  class:pressed
  class:interactive
  class:custom={styleBg != null}
  class:widget={tile.widget != null}
  class:tinted={tint != null}
  data-tile={tile.id}
  role={interactive ? 'button' : undefined}
  aria-label={tile.label ?? tile.widget?.kind ?? undefined}
  style:grid-column="{tile.pos[0] + 1} / span {tile.span[0]}"
  style:grid-row="{tile.pos[1] + 1} / span {tile.span[1]}"
  style:--tile-bg={styleBg}
  style:--tile-fg={styleFg}
  style:--i={index}
  style:--accent={tint}
>
  <div class="face">
    {#if tile.widget}
      <WidgetSlot {tile} widget={tile.widget} {send} {activeSub} {flashes} />
    {:else}
      <div class="content">
        {#if tile.icon}
          <div class="icon-wrap">
            {#if tile.has.hold}
              <div class="hold"><HoldRing active={pressed} ms={holdMs} size="100%" stroke={2.5} /></div>
            {/if}
            <div class="icon"><Icon name={tile.icon} size="100%" stroke={1.75} /></div>
          </div>
        {/if}
        {#if tile.label}<div class="label">{tile.label}</div>{/if}
      </div>
      {#if holdOnly}<div class="hint">Hold</div>{/if}
    {/if}
  </div>
  {#key flash}
    {#if flash > 0}<div class="flash" aria-hidden="true"></div>{/if}
  {/key}
</div>

<style>
  .tile {
    position: relative;
    container-type: size;
    min-width: 0;
    min-height: 0;
    border-radius: var(--radius);
    color: var(--tile-fg, var(--text));
    transform: translateZ(0);
    transition: transform 320ms var(--ease-out);
    animation: tile-in 420ms var(--ease-out) backwards;
    animation-delay: calc(var(--i) * 18ms);
  }
  /* Accent glow lives on its own layer so pressing only animates opacity. */
  .tile::after {
    content: '';
    position: absolute;
    inset: -1px;
    border-radius: inherit;
    pointer-events: none;
    opacity: 0;
    box-shadow:
      0 0 0 1px color-mix(in oklab, var(--accent) 70%, transparent),
      0 0 28px -2px var(--accent-glow),
      inset 0 0 24px -6px var(--accent-glow);
    transition: opacity 260ms var(--ease-out);
  }
  .face {
    position: absolute;
    inset: 0;
    overflow: hidden;
    border-radius: inherit;
    background:
      linear-gradient(180deg, rgb(255 255 255 / 0.075), rgb(255 255 255 / 0.02) 60%),
      var(--tile-bg, rgb(20 20 26 / 0.72));
    border: 1px solid var(--line);
    box-shadow:
      inset 0 1px 0 rgb(255 255 255 / 0.07),
      0 1px 0 rgb(0 0 0 / 0.5),
      0 10px 24px -12px rgb(0 0 0 / 0.8);
  }
  /* Album-art tint: re-derive the accent family from the tile's own --accent. */
  .tinted {
    --accent-soft: color-mix(in oklab, var(--accent) 22%, transparent);
    --accent-glow: color-mix(in oklab, var(--accent) 55%, transparent);
    --accent-ink: color-mix(in oklab, var(--accent) 70%, white);
  }
  .tinted .face { border-color: color-mix(in oklab, var(--accent) 30%, var(--line)); }
  .tinted::before {
    /* Resting glow in the art colour. */
    content: '';
    position: absolute;
    inset: 0;
    border-radius: inherit;
    pointer-events: none;
    box-shadow: 0 0 32px -8px var(--accent-glow);
    opacity: 0.8;
    transition: opacity 600ms var(--ease-out);
  }
  .custom .face { border-color: color-mix(in oklab, var(--tile-bg) 60%, white 12%); }
  .face::before {
    /* Top sheen. */
    content: '';
    position: absolute;
    inset: 0 0 55% 0;
    background: radial-gradient(120% 100% at 50% 0%, rgb(255 255 255 / 0.06), transparent 70%);
    pointer-events: none;
  }

  .tile.pressed {
    transform: scale(0.96);
    transition: transform 110ms var(--ease-out);
  }
  .tile.pressed::after { opacity: 1; transition-duration: 90ms; }

  .content {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: clamp(4px, 7cqmin, 12px);
    padding: 8cqmin;
    text-align: center;
  }
  .icon-wrap {
    position: relative;
    width: clamp(20px, 30cqmin, 64px);
    aspect-ratio: 1;
    display: grid;
    place-items: center;
  }
  .icon { width: 100%; height: 100%; transition: transform 200ms var(--ease-out); }
  .pressed .icon { color: var(--accent-ink); }
  .hold { position: absolute; inset: -18%; }
  .hold + .icon { width: 70%; height: 70%; }
  .content:has(.hold) { gap: clamp(8px, 12cqmin, 20px); }
  .label {
    max-width: 100%;
    font-size: clamp(10.5px, 12.5cqmin, 17px);
    font-weight: 600;
    letter-spacing: -0.005em;
    line-height: 1.15;
    color: var(--tile-fg, rgb(243 243 246 / 0.86));
    overflow: hidden;
    text-overflow: ellipsis;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
  }
  .hint {
    position: absolute;
    top: 7cqmin;
    right: 8cqmin;
    font-size: clamp(8px, 7cqmin, 10.5px);
    font-weight: 700;
    letter-spacing: 0.12em;
    text-transform: uppercase;
    color: var(--faint);
  }

  @container (max-width: 96px) { .hint { display: none; } }

  .flash {
    position: absolute;
    inset: 0;
    border-radius: inherit;
    pointer-events: none;
    background: radial-gradient(closest-side, var(--accent-glow), transparent);
    animation: flash 520ms var(--ease-out) forwards;
  }

  @keyframes tile-in {
    from { opacity: 0; transform: translateY(10px) scale(0.97); }
  }
  @keyframes flash {
    from { opacity: 0.9; transform: scale(0.6); }
    to { opacity: 0; transform: scale(1.25); }
  }
</style>
