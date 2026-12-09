<!--
  Audio visualizer. The host streams 48 bands at ~30 fps while this is on screen; vis/engine.ts
  smooths them (fast attack, slow release), tracks peaks and beats and draws the chosen style
  (vis/render.ts) on requestAnimationFrame. Silence shows a calm idle animation; a hidden page
  draws nothing. Colours come from the theme where the card sits (accent, text, muted; candy and
  ink cards set --vis-ink), or a rainbow, or the album art's palette.
-->
<script lang="ts">
  import { untrack } from 'svelte';
  import { live, onFrame } from '../lib/live.svelte';
  import type { VisColor, VisStyle } from '../lib/protocol';
  import { visEngine, type VisHandle } from './vis/engine';

  let { style = 'bars', color = 'accent', caps = true, frames = onFrame }: {
    style?: VisStyle;
    color?: VisColor;
    /** Bars: falling peak-hold caps. */
    caps?: boolean;
    /** Where band frames come from (the host stream; previews pass sample frames). */
    frames?: typeof onFrame;
  } = $props();

  let wrap: HTMLDivElement;
  let canvas: HTMLCanvasElement;
  let vis: VisHandle | null = null;

  // Album art for the radial centre.
  let art = $state<HTMLImageElement | null>(null);
  const artUrl = $derived(style === 'radial' && live.nowPlaying?.title ? live.nowPlaying.artUrl : null);
  $effect(() => {
    const url = artUrl;
    if (!url) {
      art = null;
      return;
    }
    const img = new Image();
    img.onload = () => { if (artUrl === url) art = img; };
    img.src = url;
  });
  const palette = $derived(live.nowPlaying?.title ? (live.nowPlaying.palette ?? null) : null);

  $effect(() => {
    const source = frames;
    const v = untrack(() => visEngine(wrap, canvas, source, { style, color, caps, palette: null, art: null }));
    vis = v;
    return () => {
      v.destroy();
      vis = null;
    };
  });
  $effect(() => {
    vis?.set({ style, color, caps, palette: color === 'palette' ? palette : null, art });
  });
</script>

<div class="viz" bind:this={wrap} aria-label="Audio visualizer" role="img">
  <canvas bind:this={canvas}></canvas>
</div>

<style>
  .viz {
    position: absolute;
    inset: 0;
    background: radial-gradient(90% 70% at 50% 100%, var(--accent-soft), transparent 70%);
  }
  canvas { display: block; width: 100%; height: 100%; }
</style>
