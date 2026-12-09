<!--
  The wallpaper behind everything: none (the classic accent glow), a colour, a gradient, an
  uploaded image, the current album art (blurred, slowly drifting), a live WebGL shader or a
  still SVG pattern (drip, sparkle: wallpapers/pattern.ts, painted once, no frames).
  Pictures are baked once with their blur/saturation (wallpapers/image.ts); the live shader runs
  in a paced loop (wallpapers/gl.ts) that follows the quality tier and stops while hidden or
  paused. Tilt parallax moves the whole picture layer a few pixels.
-->
<script lang="ts">
  import { untrack } from 'svelte';
  import { fade } from 'svelte/transition';
  import { driftTiming, resumeDelay } from '../lib/drift';
  import { mediaUrl } from '../lib/host';
  import { startParallax } from '../lib/parallax';
  import type { Wallpaper } from '../lib/protocol';
  import type { Tier } from '../lib/quality';
  import { livePalette, parseHex, patternInk, saturateHex } from '../lib/theme';
  import { aurora } from '../wallpapers/aurora';
  import { canvasSize, createLiveLoop, createRenderer, type LiveShader } from '../wallpapers/gl';
  import { LiveWallpaper, wallpaperMotion } from '../wallpapers/live';
  import { grain } from '../wallpapers/grain';
  import { bakeImage, releaseBaked } from '../wallpapers/image';
  import { ALBUM_BACKGROUND } from '../lib/bountiful';
  import LyricsStage from './LyricsStage.svelte';
  import { orbs } from '../wallpapers/orbs';
  import { isPattern, patternPaint } from '../wallpapers/pattern';

  let { wallpaper, albumArt = null, albumPalette = null, tier = 1, accent = '#7c5cff', paused = false, onframe }: {
    wallpaper: Wallpaper;
    /** Current album art (data URL), for `album_art`. */
    albumArt?: string | null;
    /** The host's colours for the cover (Bountiful looks fall back to them). */
    albumPalette?: string[] | null;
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

  // Effects below read primitives only: a new-but-equal wallpaper object must not re-bake a
  // picture or restart the shader (App also hands over a structurally stable object).
  const kind = $derived(wallpaper.kind);
  const sat = $derived(Math.max(0, Math.min(2, wallpaper.saturation)));
  const blurPx = $derived(wallpaper.blur);
  const imageFile = $derived(kind === 'image' ? wallpaper.image : null);
  /** Drip and sparkle are still patterns in the static paint, not shaders. */
  const pattern = $derived(kind === 'live' && isPattern(wallpaper.live) ? wallpaper.live : null);
  const liveName = $derived(kind === 'live' && !pattern ? wallpaper.live : null);
  const parallax = $derived(wallpaper.parallax);
  /** Album art drawn as a Bountiful Lyrics backdrop (frosted, grain, cinematic, ambient), not Tessel's drift. */
  const albumLook = $derived(kind === 'album_art' && wallpaper.album_look && wallpaper.album_look !== 'drift' ? wallpaper.album_look : null);
  const bountifulLook = $derived(albumLook ? { style: 'fisheye' as const, font: 'jakarta' as const, background: ALBUM_BACKGROUND[albumLook], glow: 'none' as const } : null);
  const dim = $derived(kind === 'none' ? 0 : Math.max(0, Math.min(0.95, wallpaper.dim)));
  const still = $derived(tier === 3 || paused);
  /** Drift animations run at tier 1 only; a frame probe measures them (wallpapers/live.ts). */
  const motion = $derived(wallpaperMotion(kind, tier, paused));
  const drifting = $derived(motion.drift);
  const probing = $derived(motion.probe);

  // ── Static paint: colour, gradient, and the fallback under pictures / failed WebGL. ──

  const hexA = (hex: string, a: number) => {
    const c = parseHex(hex);
    return c ? `rgb(${c[0]} ${c[1]} ${c[2]} / ${a})` : 'transparent';
  };
  function meshGradient(stops: string[], angle = 155): string {
    const s = stops.map((c) => saturateHex(c, sat));
    const last = s[s.length - 1];
    const mid = s[Math.floor(s.length / 2)];
    return [
      `radial-gradient(80% 65% at 88% 8%, ${hexA(last, 0.5)}, transparent 70%)`,
      `radial-gradient(70% 60% at 8% 96%, ${hexA(mid, 0.45)}, transparent 70%)`,
      `linear-gradient(${angle}deg, ${s.join(', ')})`,
    ].join(', ');
  }
  const paint = $derived.by(() => {
    const color = parseHex(wallpaper.color) ? wallpaper.color : '#0b0b10';
    if (kind === 'color') return saturateHex(color, sat);
    const stops = wallpaper.gradient.filter((c) => parseHex(c));
    if (kind === 'gradient' && stops.length >= 2) return meshGradient(stops, wallpaper.angle ?? 155);
    if (kind === 'gradient' && stops.length === 1) return saturateHex(stops[0], sat);
    if (pattern) return patternPaint(pattern, saturateHex(color, sat), saturateHex(patternInk(wallpaper), sat));
    // Pictures (while loading / missing) and live without WebGL: the live palette as a gradient.
    const [c0, c1, c2] = livePalette(wallpaper, accent);
    return meshGradient([c0, c1, c2]);
  });

  // ── Pictures: baked with blur + saturation. ──

  let photo = $state<string | null>(null);
  $effect(() => {
    const file = imageFile;
    const blur = blurPx;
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
    const src = kind === 'album_art' && !albumLook ? albumArt : null;
    const blur = Math.max(ALBUM_BLUR, blurPx);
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

  let liveBox = $state<HTMLDivElement>();
  let glFailed = $state(false);
  let engine = $state.raw<LiveWallpaper | null>(null);

  const hexVec = (hex: string): [number, number, number] => {
    const c = parseHex(hex) ?? [0, 0, 0];
    return [c[0] / 255, c[1] / 255, c[2] / 255];
  };
  const uniforms = $derived({ colors: livePalette(wallpaper, accent).map(hexVec), saturation: sat });

  // One engine per mounted box; each renderer inside it gets a fresh canvas (never a lost one).
  $effect(() => {
    const box = liveBox;
    if (!box) return;
    const e = new LiveWallpaper({
      makeCanvas() {
        const c = document.createElement('canvas');
        c.className = 'live';
        box.append(c);
        return c;
      },
      dropCanvas: (c) => c.remove(),
      createRenderer,
      createLoop: createLiveLoop,
      size: (shader, t) => canvasSize(box.clientWidth, box.clientHeight, shader, t),
      onFrame: (dt) => onframe?.(dt),
      onFailed: (f) => (glFailed = f),
    });
    const ro = new ResizeObserver(() => e.resize());
    ro.observe(box);
    engine = e;
    return () => {
      ro.disconnect();
      e.destroy();
      engine = null;
    };
  });
  // Driven by values: an equal spec is a no-op inside the engine.
  $effect(() => {
    engine?.update({ shader: liveName ? (SHADERS[liveName] ?? aurora) : null, tier, paused, uniforms });
  });
  // Back in view after a context loss: try again.
  $effect(() => {
    if (!paused) untrack(() => engine)?.retry();
  });

  // Drifting backdrops (album art, classic): an empty paced loop reports frame times.
  $effect(() => {
    if (!probing) return;
    const probe = createLiveLoop({ tier: untrack(() => tier), draw: () => {}, onFrame: (dt) => onframe?.(dt) });
    return () => probe.stop();
  });

  // Freezing a drift (tier 2+, asleep): the drifting layer stops being an animated, GPU-promoted
  // layer. A paused CSS animation stays promoted, and on the Tab A8 every repaint of anything (a
  // clock tick, a gauge) then re-composites that oversized layer under all the glass: 50–70 ms
  // frames. So the animation is dropped; it holds where it was (--frozen-at), read just before the
  // `frozen` class lands, and restarts from that point (--drift-delay) when it unfreezes.
  let classicEl = $state<HTMLDivElement>();
  let artEl = $state<HTMLDivElement>();
  $effect.pre(() => {
    if (drifting) return;
    untrack(() => {
      const hold = (el: HTMLElement | undefined, pseudo: string | null) => {
        if (!el || el.style.getPropertyValue('--frozen-at')) return;
        // Both read before anything is written: a new --drift-delay retimes the still-running
        // animation at once, so a transform read after it would be from the wrong point.
        const t = getComputedStyle(el, pseudo).transform;
        const timing = driftTiming(el);
        if (t && t !== 'none') el.style.setProperty('--frozen-at', t);
        // Where the loop had got to, so it resumes from there on unfreeze instead of jumping back
        // to its first frame.
        if (timing) el.style.setProperty('--drift-delay', `${resumeDelay(timing)}ms`);
      };
      hold(classicEl, '::before');
      hold(artEl, null);
    });
    return () => {
      classicEl?.style.removeProperty('--frozen-at');
      artEl?.style.removeProperty('--frozen-at');
    };
  });

  // ── Tilt parallax. ──

  let layer = $state<HTMLDivElement>();
  $effect(() => {
    if (!layer || !parallax || still) return;
    return startParallax(layer, PARALLAX_PX);
  });
</script>

<div class="backdrop" class:still class:frozen={!drifting} aria-hidden="true">
  {#if kind === 'none'}
    <div class="classic" bind:this={classicEl} transition:fade={{ duration: 500 }}></div>
  {:else}
    <div class="layer" bind:this={layer}>
      {#key kind}
        <div class="paint" style:background={paint} transition:fade={{ duration: 500 }}></div>
      {/key}
      {#if kind === 'image' && photo}
        {#key photo}
          <div class="photo" style:background-image="url('{photo}')" transition:fade={{ duration: 600 }}></div>
        {/key}
      {:else if bountifulLook}
        {#key albumLook}
          <div class="bl-wall" transition:fade={{ duration: 900 }}>
            <LyricsStage look={bountifulLook} art={albumArt} hostPalette={albumPalette} showLyrics={false} glow={false} paused={still} />
          </div>
        {/key}
      {:else if kind === 'album_art' && art}
        {#key art}
          <div class="art" bind:this={artEl} style:background-image="url('{art}')" transition:fade={{ duration: 1200 }}></div>
        {/key}
      {:else if kind === 'live' && !pattern}
        <div class="live-box" class:failed={glFailed} bind:this={liveBox}></div>
      {/if}
    </div>
    {#if kind === 'gradient' || (kind === 'album_art' && !albumLook) || kind === 'image'}<div class="grain"></div>{/if}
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
  .art {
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
    animation-delay: var(--drift-delay, 0s);
    will-change: transform;
  }
  /* Frozen: a still, unpromoted layer held where the drift was (see the script). */
  .frozen .art {
    animation: none;
    will-change: auto;
    transform: var(--frozen-at, translate3d(0, -2.5%, 0) scale(1.04));
  }
  .frozen .classic::before {
    animation: none;
    will-change: auto;
    transform: var(--frozen-at, translate3d(-3%, -2%, 0));
  }
  @keyframes art-drift {
    0% { transform: translate3d(0, -2.5%, 0) scale(1.04); }
    25% { transform: translate3d(2.5%, 0, 0) scale(1.08); }
    50% { transform: translate3d(0, 2.5%, 0) scale(1.04); }
    75% { transform: translate3d(-2.5%, 0, 0) scale(1); }
    100% { transform: translate3d(0, -2.5%, 0) scale(1.04); }
  }
  .bl-wall {
    position: absolute;
    inset: 0;
  }
  .live-box {
    position: absolute;
    inset: 0;
  }
  .live-box.failed { display: none; }
  .live-box > :global(canvas.live) {
    position: absolute;
    inset: 0;
    display: block;
    width: 100%;
    height: 100%;
    animation: live-in 700ms var(--ease-out) both;
  }
  @keyframes live-in {
    from { opacity: 0; }
  }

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
    animation-delay: var(--drift-delay, 0s);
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
