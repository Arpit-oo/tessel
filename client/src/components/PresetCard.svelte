<!--
  A preset as a tiny live deck: its wallpaper, a clock and six cards drawn in the preset's own
  tile style, radius, gap, font and accent (one card glows, as if pressed). Colours come from the
  client mirror of the host's presets (lib/presets.ts). Live wallpapers drift slowly; an imported
  Omarchy theme shows its first background.
-->
<script lang="ts">
  import { wallPaint } from '../lib/customise';
  import type { Preset } from '../lib/presets';
  import { mediaUrl } from '../lib/host';
  import { ui } from '../lib/icons';
  import { CANDY, candySwatch, fontStack, inkOn, isLightColor, mixHex } from '../lib/theme';
  import { isPattern } from '../wallpapers/pattern';
  import Icon from './Icon.svelte';

  let { preset, active, onpick }: { preset: Preset<string>; active: boolean; onpick: () => void } = $props();

  const t = $derived(preset.theme);
  const w = $derived(preset.wallpaper);
  const light = $derived(!isLightColor(t.text));
  /** Thumbnail scale: the deck's px values shrink to about a third. */
  const K = 0.34;

  /** Still patterns (drip, sparkle) are drawn smaller than on the deck and don't drift. */
  const pattern = $derived(w.kind === 'live' && isPattern(w.live));
  const paint = $derived(wallPaint(w, t.accent, w.live === 'drip' ? 0.34 : 0.24));

  /** The thumbnail's cards by grid position (clock, two, the hot one; two, the wide one). */
  const CARDS: [number, number][] = [[0, 0], [2, 0], [3, 0], [0, 1], [1, 1], [2, 1]];
  /** Candy: each card its own colour and ink, as on the deck. */
  const candy = (i: number) => (t.tile_style === 'candy' ? CANDY[candySwatch(CARDS[i])] : null);

  const tile = $derived.by(() => {
    const op = t.tile_opacity;
    const ink = t.text;
    switch (t.tile_style) {
      case 'ink':
        return { bg: light ? `rgb(251 248 241 / ${op})` : `rgb(22 22 30 / ${op})`, border: ink, sheen: 'transparent', bw: '1.5px', shadow: `2px 2px 0 ${ink}` };
      case 'candy':
        return { bg: CANDY[0].fill, border: 'transparent', sheen: 'transparent', shadow: '0 4px 8px -5px rgb(70 20 45 / 0.5)' };
      case 'glow':
        return {
          bg: `color-mix(in oklab, ${t.accent} 22%, ${light ? `rgb(255 255 255 / ${Math.max(op, 0.75)})` : `rgb(20 12 14 / ${Math.max(op, 0.75)})`})`,
          border: `color-mix(in oklab, ${t.accent} 30%, transparent)`,
          sheen: `color-mix(in oklab, ${t.accent} 20%, transparent)`,
          shadow: `0 0 12px -4px color-mix(in oklab, ${t.accent} 55%, transparent)`,
        };
      case 'solid':
        return { bg: light ? `rgb(255 253 248 / ${op})` : mixHex(w.color, ink, 0.1), border: light ? 'rgb(28 35 51 / 0.12)' : 'rgb(255 255 255 / 0.06)', sheen: 'transparent' };
      case 'outline':
        return { bg: 'transparent', border: `color-mix(in oklab, ${ink} 30%, transparent)`, sheen: 'transparent' };
      case 'minimal':
        return { bg: 'transparent', border: 'transparent', sheen: 'transparent' };
      default:
        return { bg: light ? `rgb(255 255 255 / ${op})` : `rgb(16 16 24 / ${op})`, border: light ? 'rgb(28 35 51 / 0.1)' : 'rgb(255 255 255 / 0.16)', sheen: 'rgb(255 255 255 / 0.12)' };
    }
  });
</script>

<button
  class="preset"
  class:active
  aria-pressed={active}
  aria-label="{preset.label} preset"
  onclick={onpick}
  style:--p-accent={t.accent}
  style:--p-text={t.text}
  style:--p-muted={t.muted}
  style:--p-radius="{Math.max(3, t.radius * K)}px"
  style:--p-gap="{Math.max(3, t.gap * K)}px"
  style:--p-tile-bg={tile.bg}
  style:--p-tile-border={tile.border}
  style:--p-sheen={tile.sheen}
  style:--p-tile-bw={tile.bw ?? '1px'}
  style:--p-tile-shadow={tile.shadow ?? '0 0 #0000'}
  style:--p-font={fontStack(t.font)}
>
  <div class="deck" class:live={w.kind === 'live' && !pattern} style:background={paint}>
    {#if w.kind === 'live' && !pattern}<div class="drift" style:background={paint}></div>{/if}
    {#if w.kind === 'image' && w.image}<img class="pic" src={mediaUrl(w.image)} alt="" loading="lazy" decoding="async" />{/if}
    <div class="dim" style:opacity={w.dim * 0.6}></div>
    <div class="grid" class:ink={t.tile_style === 'ink'}>
      {#snippet card(i: number, cls: string)}
        {@const c = candy(i)}
        <div class="c {cls}" class:candy={c != null} style:--c-bg={c?.fill} style:--c-ink={c?.ink}>
          {#if cls === 'clock'}<b>12:45</b><span>Mon 8</span>
          {:else if cls === 'wide'}<span class="bar"></span><span class="bar short"></span>
          {:else}<i></i>{/if}
        </div>
      {/snippet}
      {@render card(0, 'clock')}
      {@render card(1, '')}
      {@render card(2, 'hot')}
      {@render card(3, '')}
      {@render card(4, '')}
      {@render card(5, 'wide')}
    </div>
    {#if active}<span class="tick" style:color={inkOn(t.accent)}><Icon node={ui.Check} size={14} stroke={3} /></span>{/if}
  </div>
  <div class="meta">
    <span class="name" style:font-family={fontStack(t.font)}>{preset.label}</span>
    <span class="blurb">{preset.blurb}</span>
  </div>
</button>

<style>
  .preset {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 8px 8px 12px;
    text-align: left;
    border-radius: 22px;
    background: var(--surface);
    border: 1px solid var(--line);
    transition: transform 200ms var(--ease-out), border-color 200ms var(--ease-out), box-shadow 240ms var(--ease-out);
  }
  .preset:active { transform: scale(0.97); }
  .preset.active {
    border-color: var(--p-accent);
    box-shadow: 0 0 0 1px var(--p-accent), 0 18px 40px -22px var(--p-accent);
  }
  .deck {
    position: relative;
    aspect-ratio: 16 / 10;
    border-radius: 15px;
    overflow: hidden;
    isolation: isolate;
    box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.06);
  }
  .drift {
    position: absolute;
    inset: -25%;
    z-index: -1;
    opacity: 0.8;
    animation: drift 14s ease-in-out infinite alternate;
  }
  @keyframes drift {
    from { transform: translate3d(-6%, -4%, 0) rotate(0deg); }
    to { transform: translate3d(6%, 5%, 0) rotate(12deg); }
  }
  .dim { position: absolute; inset: 0; background: #000; z-index: -1; }
  .pic { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; z-index: -1; }
  .grid {
    position: absolute;
    inset: 9px;
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    grid-template-rows: repeat(2, 1fr);
    gap: var(--p-gap);
    font-family: var(--p-font);
  }
  .c {
    display: grid;
    place-items: center;
    border-radius: var(--p-radius);
    background: var(--p-tile-bg);
    border: var(--p-tile-bw) solid var(--p-tile-border);
    box-shadow: inset 0 1px 0 var(--p-sheen), var(--p-tile-shadow);
  }
  /* Candy: every card its own block colour; icons, clock and bars in that card's ink. */
  .c.candy { background: var(--c-bg); --p-text: var(--c-ink); --p-muted: color-mix(in srgb, var(--c-ink) 70%, var(--c-bg)); --p-accent: var(--c-ink); }
  .c.candy.hot { border-color: transparent; box-shadow: 0 0 0 1.5px var(--c-ink), var(--p-tile-shadow); }
  /* Ink: the pressed card sinks into its shadow. */
  .ink .c.hot { transform: translate(1.5px, 1.5px); box-shadow: 0.5px 0.5px 0 var(--p-tile-border); border-color: var(--p-tile-border); }
  .c i {
    width: 34%;
    aspect-ratio: 1;
    border-radius: 30%;
    background: var(--p-muted);
  }
  .clock {
    grid-column: span 2;
    place-items: center start;
    align-content: center;
    gap: 1px;
    padding: 0 9px;
    color: var(--p-text);
  }
  .clock b { font-size: 17px; font-weight: 800; letter-spacing: -0.03em; line-height: 1; }
  .clock span { font-size: 8px; font-weight: 700; color: var(--p-muted); }
  .hot {
    border-color: var(--p-accent);
    box-shadow: 0 0 0 1px var(--p-accent), 0 0 14px color-mix(in oklab, var(--p-accent) 60%, transparent);
  }
  .hot i { background: var(--p-accent); }
  .wide { grid-column: span 2; place-items: center start; align-content: center; gap: 4px; padding: 0 9px; }
  .bar { display: block; width: 70%; height: 4px; border-radius: 4px; background: var(--p-accent); }
  .bar.short { width: 42%; background: var(--p-muted); }
  .tick {
    position: absolute;
    top: 7px;
    right: 7px;
    width: 22px;
    height: 22px;
    display: grid;
    place-items: center;
    border-radius: 50%;
    background: var(--p-accent);
    box-shadow: 0 2px 8px rgb(0 0 0 / 0.4);
  }
  .meta { display: flex; flex-direction: column; gap: 2px; padding: 0 6px; }
  .name { font-size: 16px; font-weight: 800; letter-spacing: -0.02em; }
  .blurb { font-size: 12.5px; color: var(--muted); }
</style>
