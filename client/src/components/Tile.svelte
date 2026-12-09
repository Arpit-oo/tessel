<!-- One deck tile. Gestures are handled by the Deck (one tracker for the whole grid); this only renders. -->
<script lang="ts">
  import { mediaUrl } from '../lib/host';
  import { live } from '../lib/live.svelte';
  import type { ClientMsg, TileView } from '../lib/protocol';
  import { CANDY, candySwatch, parseHex, safeColor, tileInk } from '../lib/theme';
  import HoldRing from './HoldRing.svelte';
  import Icon from './Icon.svelte';
  import WidgetSlot from './WidgetSlot.svelte';

  let { tile, pressed = false, flash = 0, index = 0, holdMs = 800, send, activeSub = null, flashes = {}, deck = false }: {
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
    /** On the live deck (not an editor preview): widgets show their deck-only controls. */
    deck?: boolean;
  } = $props();

  /** Music tiles glow in the album art's colour. */
  const tint = $derived(
    tile.widget?.kind === 'now_playing' || tile.widget?.kind === 'visualizer' ? live.tint : null,
  );

  const interactive = $derived(tile.has.tap || tile.has.long || tile.has.double || tile.has.hold);
  const holdOnly = $derived(tile.has.hold && !tile.has.tap && !tile.has.long && !tile.has.double);
  const styleBg = $derived(safeColor(tile.style?.bg, '') || null);
  const styleFg = $derived(tileInk(styleBg, safeColor(tile.style?.fg, '') || null));
  /** Per-card accent (glow/ring) beats the album-art tint. */
  const ownAccent = $derived(safeColor(tile.style?.accent, '') || tint);
  /** Per-card glass on/off overrides the theme's tile style for this card only. */
  const look = $derived(tile.style?.glass === true ? 'glass' : tile.style?.glass === false ? 'solid' : undefined);
  const image = $derived(tile.style?.image ? mediaUrl(tile.style.image) : null);
  /** Candy cards cycle colours by grid position; only the candy style paints them. */
  const swatch = $derived(candySwatch(tile.pos));
  const candy = $derived(CANDY[swatch]);
  const candyVeil = $derived((parseHex(candy.fill) ?? [251, 246, 220]).join(' '));
</script>

<div
  class="tile"
  class:pressed
  class:interactive
  class:custom={styleBg != null}
  class:widget={tile.widget != null}
  class:tinted={ownAccent != null}
  class:has-image={image != null}
  class:has-icon={tile.icon != null}
  data-tile={tile.id}
  data-look={look}
  data-swatch={swatch}
  role={interactive ? 'button' : undefined}
  aria-label={tile.label ?? tile.widget?.kind ?? undefined}
  style:grid-column="{tile.pos[0] + 1} / span {tile.span[0]}"
  style:grid-row="{tile.pos[1] + 1} / span {tile.span[1]}"
  style:--tile-bg={styleBg}
  style:--tile-fg={styleFg}
  style:--i={index}
  style:--accent={ownAccent}
  style:--candy-fill={candy.fill}
  style:--candy-ink={candy.ink}
  style:--candy-veil={candyVeil}
>
  <div class="face">
    {#if image}<div class="photo" style:background-image="url('{image}')"></div>{/if}
    {#if tile.widget}
      <WidgetSlot {tile} widget={tile.widget} {send} {activeSub} {flashes} {deck} />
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
  /*
   * Tile looks. Each style only sets the --face-* variables; .face paints them. The theme's style
   * comes from :root[data-tile-style]; a card's own `glass` setting (data-look) overrides it.
   * A custom `bg` (--tile-bg, inline) replaces the fill in any style.
   */
  .tile {
    --face-fill: rgb(var(--glass-rgb) / var(--tile-opacity));
    --face-sheen: linear-gradient(180deg, var(--sheen), transparent 55%);
    --face-filter: blur(var(--blur-eff)) saturate(1.4);
    --face-shadow: var(--tile-shadow);
    --face-ring: 0 0 #0000;
    --face-edge: 1;

    position: relative;
    container-type: size;
    min-width: 0;
    min-height: 0;
    border-radius: var(--radius);
    color: var(--tile-fg, var(--text));
    transform: translateZ(0);
    transition: transform 320ms var(--ease-out);
    /* Transform only: an ancestor fading in would cut the glass off from the wallpaper. */
    animation: tile-in 420ms var(--ease-out) backwards;
    animation-delay: calc(var(--i) * 18ms);
  }
  :global(:root[data-tile-style='solid']) .tile:not([data-look]),
  .tile[data-look='solid'] {
    --face-fill: rgb(var(--solid-rgb) / max(var(--tile-opacity), 0.88));
    --face-filter: none;
  }
  :global(:root[data-tile-style='outline']) .tile:not([data-look]) {
    --face-fill: rgb(var(--glass-rgb) / calc(var(--tile-opacity) * 0.5));
    --face-sheen: linear-gradient(transparent, transparent);
    --face-filter: none;
    --face-shadow: 0 0 #0000;
    --face-ring: inset 0 0 0 1.5px var(--outline);
    --face-edge: 0;
  }
  :global(:root[data-tile-style='minimal']) .tile:not([data-look]) {
    --face-fill: transparent;
    --face-sheen: linear-gradient(transparent, transparent);
    --face-filter: none;
    --face-shadow: 0 0 #0000;
    --face-edge: 0;
  }
  /*
   * Ink: a sticker. A flat paper fill, a thick outline and a hard offset shadow, both in the text
   * colour; pressing pushes the card down into its shadow. Dot displays and gauges draw in the
   * (readable) accent ink, not the raw accent.
   */
  :global(:root[data-tile-style='ink']) .tile:not([data-look]) {
    --face-fill: rgb(var(--paper-rgb) / var(--tile-opacity));
    --face-sheen: linear-gradient(transparent, transparent);
    --face-filter: none;
    --face-ring: inset 0 0 0 2.5px var(--text);
    --face-shadow: 4px 4px 0 var(--text);
    --face-edge: 0;
    --dot-lit: var(--accent-ink);
    --vis-ink: var(--accent-ink);
  }
  :global(:root[data-tile-style='ink']) .tile.pressed:not([data-look]) {
    --face-shadow: 1px 1px 0 var(--text);
    transform: translate(3px, 3px);
  }
  /* No glow halo: the press shows as the card sinking. */
  :global(:root[data-tile-style='ink']) .tile.pressed:not([data-look])::after { opacity: 0; }
  /*
   * Candy: solid blocks cycling through four colours by position (lib/theme.ts CANDY), each with
   * its own ink. Everything inside (labels, gauges, dot clocks, now playing) re-inks to match.
   */
  :global(:root[data-tile-style='candy']) .tile:not([data-look]) {
    --face-fill: var(--candy-fill);
    --face-sheen: linear-gradient(transparent, transparent);
    --face-filter: none;
    --face-shadow: 0 12px 24px -16px rgb(70 20 45 / 0.5);
    --face-edge: 0;
  }
  :global(:root[data-tile-style='candy']) .tile:not([data-look]):not(.custom):not(.has-image) {
    color: var(--candy-ink);
    --text: var(--candy-ink);
    /* CANDY_MUTED: 88% ink, >= 4.5:1 on every fill. */
    --muted: color-mix(in srgb, var(--candy-ink) 88%, var(--candy-fill));
    --faint: var(--muted);
    --track: color-mix(in srgb, var(--candy-ink) 18%, transparent);
    --accent-ink: var(--candy-ink);
    --accent-soft: color-mix(in srgb, var(--candy-ink) 14%, transparent);
    --accent-glow: color-mix(in srgb, var(--candy-ink) 32%, transparent);
    --dot-lit: var(--candy-ink);
    --dot-glow: color-mix(in srgb, var(--candy-ink) 30%, transparent);
    --dot-off: color-mix(in srgb, var(--candy-ink) 10%, transparent);
    --vis-ink: var(--candy-ink);
    --veil: var(--candy-veil);
    --text-shadow: none;
  }
  /*
   * Glow: a solid fill tinted by the accent (wine on Arcade's red), a warm corner light and a
   * soft accent glow around the card.
   */
  :global(:root[data-tile-style='glow']) .tile:not([data-look]) {
    --face-fill: color-mix(in oklab, var(--accent) 22%, rgb(var(--glow-base) / max(var(--tile-opacity), 0.75)));
    --face-sheen: radial-gradient(120% 90% at 0% 0%, color-mix(in oklab, var(--accent) 18%, transparent), transparent 60%);
    --face-filter: none;
    --face-ring: inset 0 0 0 1px color-mix(in oklab, var(--accent) 30%, transparent);
    --face-shadow: 0 16px 34px -18px var(--shadow-deep), 0 0 30px -12px var(--accent-glow);
    --face-edge: 0.5;
  }
  /* Minimal on a dark wallpaper: a soft shadow keeps bare icons and labels legible. */
  :global(:root[data-tile-style='minimal'][data-scheme='dark']) .tile:not([data-look]) .content {
    filter: drop-shadow(0 1px 8px rgb(0 0 0 / 0.55));
  }

  .face {
    position: absolute;
    inset: 0;
    overflow: hidden;
    border-radius: inherit;
    background: var(--face-sheen), var(--tile-bg, var(--face-fill));
    -webkit-backdrop-filter: var(--face-filter);
    backdrop-filter: var(--face-filter);
    box-shadow: var(--face-ring), var(--face-shadow);
    animation: face-in 420ms var(--ease-out) backwards;
    animation-delay: calc(var(--i) * 18ms);
  }
  /* The 1px light edge: bright along the top, fading down the sides (a masked gradient ring). */
  .face::after {
    content: '';
    position: absolute;
    inset: 0;
    z-index: 2;
    padding: 1px;
    border-radius: inherit;
    pointer-events: none;
    opacity: var(--face-edge);
    background: linear-gradient(
      180deg,
      var(--edge-hi),
      var(--edge-lo) 38%,
      var(--edge-lo) 72%,
      color-mix(in oklab, var(--edge-hi) 25%, transparent)
    );
    -webkit-mask: linear-gradient(#000 0 0) content-box, linear-gradient(#000 0 0);
    -webkit-mask-composite: xor;
    mask: linear-gradient(#000 0 0) content-box, linear-gradient(#000 0 0);
    mask-composite: exclude;
  }
  .custom .face::after {
    background: linear-gradient(180deg, color-mix(in oklab, var(--tile-bg) 50%, white 30%), transparent 60%);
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
  /* Own accent (card `accent`, or the album-art tint on music tiles): re-derive the family. */
  .tinted {
    --accent-soft: color-mix(in oklab, var(--accent) 22%, transparent);
    --accent-glow: color-mix(in oklab, var(--accent) 55%, transparent);
    --accent-ink: color-mix(in oklab, var(--accent) 70%, white);
  }
  .tinted .face::after {
    background: linear-gradient(180deg, color-mix(in oklab, var(--accent) 55%, var(--edge-hi)), var(--edge-lo) 45%, transparent);
  }
  .tinted::before {
    /* Resting glow in the accent colour. */
    content: '';
    position: absolute;
    inset: 0;
    border-radius: inherit;
    pointer-events: none;
    box-shadow: 0 0 32px -8px var(--accent-glow);
    /* Only where the style draws a card at all (not outline/minimal). */
    opacity: calc(0.8 * var(--face-edge));
    transition: opacity 600ms var(--ease-out);
  }

  .tile.pressed {
    transform: scale(0.96);
    transition: transform 110ms var(--ease-out);
  }
  .tile.pressed::after { opacity: 1; transition-duration: 90ms; }

  /* Card picture: fills the card, a scrim under the label, content to the bottom-left. */
  .photo {
    position: absolute;
    inset: 0;
    background-size: cover;
    background-position: center;
  }
  .photo::after {
    content: '';
    position: absolute;
    inset: 0;
    background: linear-gradient(0deg, rgb(0 0 0 / 0.62), rgb(0 0 0 / 0.1) 55%, transparent);
  }
  .has-image { color: var(--tile-fg, #fff); }
  .has-image .content {
    justify-content: flex-end;
    align-items: flex-start;
    text-align: left;
  }
  .has-image .icon-wrap { width: clamp(18px, calc(20cqmin * var(--icon-scale)), calc(40px * var(--icon-scale))); }
  .has-image .label { color: var(--tile-fg, #fff); }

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
    width: clamp(20px, calc(30cqmin * var(--icon-scale)), calc(64px * var(--icon-scale)));
    max-width: 80cqmin;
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
    color: var(--tile-fg, color-mix(in oklab, var(--text) 90%, transparent));
    overflow: hidden;
    text-overflow: ellipsis;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
  }
  /* Labels off: icon-only cards (a card with no icon keeps its label, or it would be blank). */
  :global(:root[data-labels='off']) .has-icon .label { display: none; }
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
    from { transform: translateY(10px) scale(0.97); }
  }
  @keyframes face-in {
    from { opacity: 0; }
  }
  @keyframes flash {
    from { opacity: 0.9; transform: scale(0.6); }
    to { opacity: 0; transform: scale(1.25); }
  }
</style>
