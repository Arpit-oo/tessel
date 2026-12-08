<!--
  The wallpaper behind everything: none (the classic accent glow), a colour, a gradient, an
  uploaded image, the current album art (blurred, slowly drifting) or a live WebGL shader.
  Pictures are baked once with their blur/saturation (wallpapers/image.ts); the live shader runs
  in a paced loop (wallpapers/gl.ts) that follows the quality tier and stops while hidden or
  paused. Tilt parallax moves the whole picture layer a few pixels.
-->
<script lang="ts">
  import { untrack } from 'svelte';
  import { fade } from 'svelte/transition';
  import { mediaUrl } from '../lib/host';
  import { startParallax } from '../lib/parallax';
  import type { Wallpaper } from '../lib/protocol';
  import type { Tier } from '../lib/quality';
  import { livePalette, parseHex, saturateHex } from '../lib/theme';
  import { aurora } from '../wallpapers/aurora';
  import { canvasSize, createLiveLoop, createRenderer, type LiveLoop, type LiveShader, type Renderer } from '../wallpapers/gl';
  import { grain } from '../wallpapers/grain';
  import { bakeImage, releaseBaked } from '../wallpapers/image';
  import { orbs } from '../wallpapers/orbs';

  let { wallpaper, albumArt = null, tier = 1, accent = '#7c5cff', paused = false, onframe }: {
    wallpaper: Wallpaper;
    /** Current album art (data URL), for `album_art`. */
    albumArt?: string | null;
    tier?: Tier;
    /** Resolved accent: tints live shaders and fallbacks. */
    accent?: string;
    /** Covered (screensaver): nothing animates. */
    paused?: boolean;
    /** Live loop frame times, for the quality governor. */
    onframe?: (dtMs: number) => void;
  } = $props();

  const SHADERS: Record<string, LiveShader> = { aurora, orbs, grain };
  const PARALLAX_PX = 12;
  const ALBUM_BLUR = 44;

  const kind = $derived(wallpaper.kind);
  const sat = $derived(Math.max(0, Math.min(2, wallpaper.saturation)));
  const dim = $derived(kind === 'none' ? 0 : Math.max(0, Math.min(0.95, wallpaper.dim)));
  const still = $derived(tier === 3 || paused);

  // ── Static paint: colour, gradient, and the fallback under pictures / failed WebGL. ──

  const hexA = (hex: string, a: number) => {
    const c = parseHex(hex);
    return c ? `rgb(${c[0]} ${c[1]} ${c[2]} / ${a})` : 'transparent';
  };
  function meshGradient(stops: string[]): string {
    const s = stops.map((c) => saturateHex(c, sat));
    const last = s[s.length - 1];
    const mid = s[Math.floor(s.length / 2)];
    return [
      `radial-gradient(80% 65% at 88% 8%, ${hexA(last, 0.5)}, transparent 70%)`,
      `radial-gradient(70% 60% at 8% 96%, ${hexA(mid, 0.45)}, transparent 70%)`,
      `linear-gradient(155deg, ${s.join(', ')})`,
    ].join(', ');
  }
  const paint = $derived.by(() => {
    const color = parseHex(wallpaper.color) ? wallpaper.color : '#0b0b10';
    if (kind === 'color') return saturateHex(color, sat);
    const stops = wallpaper.gradient.filter((c) => parseHex(c));
    if (kind === 'gradient' && stops.length >= 2) return meshGradient(stops);
    if (kind === 'gradient' && stops.length === 1) return saturateHex(stops[0], sat);
    // Pictures (while loading / missing) and live without WebGL: the live palette as a gradient.
    const [c0, c1, c2] = livePalette(wallpaper, accent);
    return meshGradient([c0, c1, c2]);
  });

  // ── Pictures: baked with blur + saturation. ──

  let photo = $state<string | null>(null);
  $effect(() => {
    const file = kind === 'image' ? wallpaper.image : null;
    const blur = wallpaper.blur;
    const s = sat;
    if (!file) {
      photo = null;
      return;
    }
    // The previous picture stays up until this one is ready, then crossfades.
    let live = true;
    let mine: string | null = null;
    bakeImage(mediaUrl(file), blur, s)
      .then((url) => {
        if (live) photo = mine = url;
        else releaseBaked(url);
      })
      .catch(() => live && (photo = null));
    return () => {
      live = false;
      const old = mine;
      setTimeout(() => releaseBaked(old), 2000);
    };
  });

  let art = $state<string | null>(null);
  $effect(() => {
    const src = kind === 'album_art' ? albumArt : null;
    const blur = Math.max(ALBUM_BLUR, wallpaper.blur);
    const s = sat * 1.15;
    if (!src) {
      art = null;
      return;
    }
    let live = true;
    let mine: string | null = null;
    bakeImage(src, blur, s)
      .then((url) => {
        if (live) art = mine = url;
        else releaseBaked(url);
      })
      .catch(() => {});
    return () => {
      live = false;
      // Revoked after the crossfade has let go of it.
      const old = mine;
      setTimeout(() => releaseBaked(old), 2000);
    };
  });

  // ── Live shader. ──

  let canvas = $state<HTMLCanvasElement>();
  let glFailed = $state(false);
  let engine = $state.raw<{ loop: LiveLoop; renderer: Renderer; shader: LiveShader } | null>(null);

  const hexVec = (hex: string): [number, number, number] => {
    const c = parseHex(hex) ?? [0, 0, 0];
    return [c[0] / 255, c[1] / 255, c[2] / 255];
  };
  const uniforms = $derived({ colors: livePalette(wallpaper, accent).map(hexVec), saturation: sat });

  $effect(() => {
    const el = canvas;
    const shader = SHADERS[wallpaper.live] ?? aurora;
    if (!el) return;
    const renderer = createRenderer(el, shader.frag, () => (glFailed = true));
    if (!renderer) {
      glFailed = true;
      return;
    }
    const box = el.parentElement!;
    const t0 = untrack(() => tier);
    renderer.resize(...canvasSize(box.clientWidth, box.clientHeight, shader, t0));
    const loop = createLiveLoop({
      tier: t0,
      draw: (t) => renderer.draw(t, { ...uniforms, seed: Math.random() }),
      onFrame: (dt) => onframe?.(dt),
    });
    engine = { loop, renderer, shader };
    return () => {
      loop.stop();
      renderer.destroy();
      engine = null;
    };
  });

  // Resolution follows the box and the tier.
  $effect(() => {
    const e = engine;
    const t = tier;
    if (!e || !canvas) return;
    const box = canvas.parentElement!;
    const fit = () => {
      e.renderer.resize(...canvasSize(box.clientWidth, box.clientHeight, e.shader, t));
      e.loop.redraw();
    };
    fit();
    e.loop.setTier(t);
    const ro = new ResizeObserver(fit);
    ro.observe(box);
    return () => ro.disconnect();
  });
  $effect(() => engine?.loop.setPaused(paused));
  // New colours show at once, even on a still frame.
  $effect(() => {
    void uniforms;
    untrack(() => engine)?.loop.redraw();
  });

  // ── Tilt parallax. ──

  let layer = $state<HTMLDivElement>();
  $effect(() => {
    if (!layer || !wallpaper.parallax || still) return;
    return startParallax(layer, PARALLAX_PX);
  });
</script>

<div class="backdrop" class:still aria-hidden="true">
  {#if kind === 'none'}
    <div class="classic" transition:fade={{ duration: 500 }}></div>
  {:else}
    <div class="layer" bind:this={layer}>
      {#key kind}
        <div class="paint" style:background={paint} transition:fade={{ duration: 500 }}></div>
      {/key}
      {#if kind === 'image' && photo}
        {#key photo}
          <div class="photo" style:background-image="url('{photo}')" transition:fade={{ duration: 600 }}></div>
        {/key}
      {:else if kind === 'album_art' && art}
        {#key art}
          <div class="art" style:background-image="url('{art}')" transition:fade={{ duration: 1200 }}></div>
        {/key}
      {:else if kind === 'live' && !glFailed}
        <canvas bind:this={canvas} class="live" transition:fade={{ duration: 700 }}></canvas>
      {/if}
    </div>
    {#if kind === 'gradient' || kind === 'album_art' || kind === 'image'}<div class="grain"></div>{/if}
    <div class="dim" style:opacity={dim}></div>
    {#if kind !== 'color'}<div class="scrim"></div>{/if}
  {/if}
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: -1;
    overflow: hidden;
    pointer-events: none;
    background: var(--bg);
  }

  /* Picture layer: oversized by the parallax travel so its edges never show. */
  .layer {
    position: absolute;
    inset: -16px;
    will-change: transform;
  }
  .paint,
  .photo,
  .art,
  .live {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
  }
  .photo {
    background-size: cover;
    background-position: center;
  }
  /* Album art: a soft, slow drift along a closed path (constant speed: no turnarounds). */
  .art {
    inset: -14%;
    width: auto;
    height: auto;
    background-size: cover;
    background-position: center;
    animation: art-drift 72s linear infinite;
    will-change: transform;
  }
  .still .art,
  .still .classic::before { animation-play-state: paused; }
  @keyframes art-drift {
    0% { transform: translate3d(0, -2.5%, 0) scale(1.04); }
    25% { transform: translate3d(2.5%, 0, 0) scale(1.08); }
    50% { transform: translate3d(0, 2.5%, 0) scale(1.04); }
    75% { transform: translate3d(-2.5%, 0, 0) scale(1); }
    100% { transform: translate3d(0, -2.5%, 0) scale(1.04); }
  }
  .live { display: block; }

  .dim {
    position: absolute;
    inset: 0;
    background: #000;
    transition: opacity 400ms var(--ease-out);
  }
  /* Keeps the top bar and the bottom row legible over busy pictures. */
  .scrim {
    position: absolute;
    inset: 0;
    background:
      linear-gradient(180deg, rgb(0 0 0 / 0.32), transparent 150px),
      linear-gradient(0deg, rgb(0 0 0 / 0.18), transparent 120px);
  }
  :global(:root[data-scheme='light']) .scrim { display: none; }
  .grain {
    position: absolute;
    inset: 0;
    opacity: 0.06;
    mix-blend-mode: overlay;
    background-image: url("data:image/svg+xml;utf8,<svg xmlns='http://www.w3.org/2000/svg' width='180' height='180'><filter id='n'><feTurbulence type='fractalNoise' baseFrequency='.9' numOctaves='3' stitchTiles='stitch'/><feColorMatrix values='0 0 0 0 1  0 0 0 0 1  0 0 0 0 1  0 0 0 .9 0'/></filter><rect width='100%' height='100%' filter='url(%23n)'/></svg>");
  }

  /* kind = none: the original Tessel backdrop (accent aurora, cool counter-light, grain). */
  .classic {
    position: absolute;
    inset: 0;
    background:
      radial-gradient(120% 80% at 50% 120%, rgb(0 0 0 / 0.6), transparent 60%),
      linear-gradient(180deg, var(--bg-2), var(--bg));
  }
  .classic::before {
    content: '';
    position: absolute;
    inset: -30%;
    background:
      radial-gradient(38% 32% at 18% 12%, color-mix(in oklab, var(--accent) 26%, transparent), transparent 70%),
      radial-gradient(30% 28% at 88% 92%, color-mix(in oklab, var(--accent) 10%, #1d6bff 8%), transparent 70%);
    filter: blur(20px);
    animation: drift 38s ease-in-out infinite alternate;
    will-change: transform;
  }
  .classic::after {
    content: '';
    position: absolute;
    inset: 0;
    opacity: 0.07;
    mix-blend-mode: overlay;
    background-image: url("data:image/svg+xml;utf8,<svg xmlns='http://www.w3.org/2000/svg' width='180' height='180'><filter id='n'><feTurbulence type='fractalNoise' baseFrequency='.9' numOctaves='3' stitchTiles='stitch'/><feColorMatrix values='0 0 0 0 1  0 0 0 0 1  0 0 0 0 1  0 0 0 .9 0'/></filter><rect width='100%' height='100%' filter='url(%23n)'/></svg>");
  }
  @keyframes drift {
    from { transform: translate3d(-3%, -2%, 0) scale(1); }
    to { transform: translate3d(4%, 3%, 0) scale(1.08); }
  }
</style>
