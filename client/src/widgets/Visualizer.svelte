<!--
  Audio visualizer. The host streams 48 bands at ~30 fps while this is on screen; the canvas eases
  toward each frame on requestAnimationFrame (fast attack, slower release) and stops drawing once
  everything has settled. Styles: bars, mirror (from the centre, both ways), radial (around the
  album art). Colours: album-art tint while music with colourful art plays, else the accent.
-->
<script lang="ts">
  import { createFrameLoop } from '../lib/frameLoop';
  import { live, onFrame } from '../lib/live.svelte';
  import { BANDS } from '../lib/widgets';

  type Style = 'bars' | 'mirror' | 'radial';
  let { style = 'bars', frames = onFrame }: {
    style?: Style;
    /** Where band frames come from (the host stream; the widget gallery passes sample frames). */
    frames?: typeof onFrame;
  } = $props();

  const ATTACK_MS = 34;
  const RELEASE_MS = 120;
  const PEAK_FALL_PER_MS = 0.0005;
  const SETTLED = 0.004;
  const MAX_DPR = 2;

  let wrap: HTMLDivElement;
  let canvas: HTMLCanvasElement;
  let w = 0;
  let h = 0;
  let dpr = 1;

  const level = new Float32Array(BANDS);
  const target = new Float32Array(BANDS);
  const peak = new Float32Array(BANDS);
  let spin = 0;

  // Colours, resolved to rgb so they can be mixed.
  type RGB = [number, number, number];
  let base: RGB = [124, 92, 255];
  let hi: RGB = [200, 190, 255];
  const rgba = (c: RGB, a = 1) => `rgba(${c[0]},${c[1]},${c[2]},${a})`;
  const mix = (a: RGB, b: RGB, t: number): RGB => [0, 1, 2].map((i) => Math.round(a[i] + (b[i] - a[i]) * t)) as RGB;

  function resolveColor(css: string): RGB | null {
    const c = document.createElement('canvas').getContext('2d');
    if (!c) return null;
    c.fillStyle = '#000';
    c.fillStyle = css;
    const v = String(c.fillStyle);
    const m = /^#([0-9a-f]{6})$/i.exec(v);
    if (m) {
      const n = parseInt(m[1], 16);
      return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
    }
    const r = /rgba?\((\d+),\s*(\d+),\s*(\d+)/.exec(v);
    return r ? [+r[1], +r[2], +r[3]] : null;
  }

  const tint = $derived(live.tint);
  $effect(() => {
    const t = tint;
    const accent = getComputedStyle(document.documentElement).getPropertyValue('--accent').trim() || '#7c5cff';
    base = resolveColor(t ?? accent) ?? [124, 92, 255];
    hi = mix(base, [255, 255, 255], 0.55);
    kick();
  });

  // Album art for the radial centre.
  let art: HTMLImageElement | null = null;
  const artUrl = $derived(style === 'radial' && live.nowPlaying?.title ? live.nowPlaying.artUrl : null);
  $effect(() => {
    const url = artUrl;
    if (!url) { art = null; kick(); return; }
    const img = new Image();
    img.onload = () => { if (artUrl === url) { art = img; kick(); } };
    img.src = url;
  });
  const playing = $derived(!!live.nowPlaying?.playing);

  function resize() {
    const r = wrap.getBoundingClientRect();
    dpr = Math.min(MAX_DPR, window.devicePixelRatio || 1);
    w = Math.max(1, r.width);
    h = Math.max(1, r.height);
    canvas.width = Math.round(w * dpr);
    canvas.height = Math.round(h * dpr);
    kick();
  }

  /**
   * Draws only while frames arrive or levels are still easing; stops ~250 ms after the stream
   * goes quiet (host silent, visualizer hidden, screensaver) and restarts on the next frame.
   */
  const loop = createFrameLoop({ step, idleMs: 250 });
  /** Draw once more (resize, colours, art) without waiting for a frame. */
  function kick() {
    if (canvas) loop.kick();
  }

  function step(dt: number): boolean {
    const up = 1 - Math.exp(-dt / ATTACK_MS);
    const down = 1 - Math.exp(-dt / RELEASE_MS);
    let moving = false;
    for (let i = 0; i < BANDS; i++) {
      const d = target[i] - level[i];
      level[i] += d * (d > 0 ? up : down);
      peak[i] = level[i] > peak[i] ? level[i] : Math.max(0, peak[i] - dt * PEAK_FALL_PER_MS);
      if (level[i] > SETTLED || peak[i] > SETTLED || Math.abs(d) > SETTLED) moving = true;
    }
    // The record spins only while the loop runs, i.e. while sound is streaming.
    if (playing && art) spin += dt * 0.00012;
    draw();
    return moving;
  }

  /** Band values for `n` bars (48, or pairs averaged to 24 when space is tight). */
  function bars(src: Float32Array, n: number): number[] {
    if (n >= BANDS) return Array.from(src);
    const k = BANDS / n;
    const out: number[] = [];
    for (let i = 0; i < n; i++) {
      let s = 0;
      for (let j = 0; j < k; j++) s += src[i * k + j];
      out.push(s / k);
    }
    return out;
  }

  function roundBar(ctx: CanvasRenderingContext2D, x: number, y: number, bw: number, bh: number, r: number) {
    ctx.beginPath();
    ctx.roundRect(x, y, bw, bh, Math.min(r, bw / 2, bh / 2));
    ctx.fill();
  }

  function draw() {
    const ctx = canvas?.getContext('2d');
    if (!ctx) return;
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.clearRect(0, 0, canvas.width, canvas.height);
    if (style === 'radial') return drawRadial(ctx);
    // Bars and mirror draw in a logical box: L along the bands, D along the magnitude. A tall box
    // is drawn rotated so the bands run bottom → top and bars grow to the right.
    const tall = h > w * 1.15;
    let L = w;
    let D = h;
    if (tall) {
      L = h;
      D = w;
      ctx.setTransform(0, -dpr, -dpr, 0, w * dpr, h * dpr); // band → up, magnitude → right
    } else {
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    }
    if (style === 'mirror') drawMirror(ctx, L, D);
    else drawBars(ctx, L, D);
  }

  function drawBars(ctx: CanvasRenderingContext2D, L: number, D: number) {
    const pad = Math.max(6, L * 0.04);
    const n = (L - pad * 2) / BANDS >= 6 ? BANDS : BANDS / 2;
    const v = bars(level, n);
    const pk = bars(peak, n);
    const slot = (L - pad * 2) / n;
    const bw = Math.max(1.5, slot * 0.6);
    const top = D * 0.1;
    const floor = D - Math.max(6, D * 0.1);
    const span = floor - top;
    const g = ctx.createLinearGradient(0, floor, 0, top);
    g.addColorStop(0, rgba(mix(base, [0, 0, 0], 0.35)));
    g.addColorStop(0.55, rgba(base));
    g.addColorStop(1, rgba(hi));
    for (let pass = 0; pass < 2; pass++) {
      // Pass 0: a wide faint copy as glow; pass 1: the bars.
      ctx.fillStyle = pass === 0 ? rgba(base, 0.16) : g;
      const gw = pass === 0 ? bw * 2 : bw;
      for (let i = 0; i < n; i++) {
        const bh = Math.max(2, v[i] * span);
        const x = pad + i * slot + (slot - gw) / 2;
        roundBar(ctx, x, floor - bh, gw, bh, gw / 2);
      }
    }
    ctx.fillStyle = rgba(hi, 0.9);
    for (let i = 0; i < n; i++) {
      if (pk[i] < 0.02) continue;
      const y = floor - Math.max(2, pk[i] * span) - 4;
      roundBar(ctx, pad + i * slot + (slot - bw) / 2, y, bw, 2, 1);
    }
    // Floor reflection line.
    ctx.fillStyle = rgba(base, 0.25);
    ctx.fillRect(pad, floor + 3, L - pad * 2, 1);
  }

  function drawMirror(ctx: CanvasRenderingContext2D, L: number, D: number) {
    const pad = Math.max(6, L * 0.03);
    const half = (L - pad * 2) / 2;
    const n = half / BANDS >= 5 ? BANDS : BANDS / 2;
    const v = bars(level, n);
    const slot = half / n;
    const bw = Math.max(1.5, slot * 0.58);
    const mid = D / 2;
    const span = D * 0.44;
    const cx = L / 2;
    const g = ctx.createLinearGradient(0, mid - span, 0, mid + span);
    g.addColorStop(0, rgba(hi, 0.95));
    g.addColorStop(0.5, rgba(base));
    g.addColorStop(1, rgba(hi, 0.95));
    for (let pass = 0; pass < 2; pass++) {
      ctx.fillStyle = pass === 0 ? rgba(base, 0.15) : g;
      const gw = pass === 0 ? bw * 2 : bw;
      for (let i = 0; i < n; i++) {
        const bh = Math.max(1, v[i] * span);
        const off = (i + 0.5) * slot - gw / 2;
        // Low bands in the middle, spreading out to both sides.
        roundBar(ctx, cx + off, mid - bh, gw, bh * 2, gw / 2);
        roundBar(ctx, cx - off - gw, mid - bh, gw, bh * 2, gw / 2);
      }
    }
    ctx.fillStyle = rgba(hi, 0.35);
    ctx.fillRect(pad, mid - 0.5, L - pad * 2, 1);
  }

  function drawRadial(ctx: CanvasRenderingContext2D) {
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    const cx = w / 2;
    const cy = h / 2;
    const m = Math.min(w, h);
    const R = m * 0.24;
    const len = m * 0.2;
    let bass = 0;
    for (let i = 0; i < 6; i++) bass += level[i];
    bass /= 6;

    // Halo pulses with the bass.
    const halo = ctx.createRadialGradient(cx, cy, R * 0.6, cx, cy, R + len * 1.2);
    halo.addColorStop(0, rgba(base, 0.1 + bass * 0.35));
    halo.addColorStop(1, rgba(base, 0));
    ctx.fillStyle = halo;
    ctx.fillRect(0, 0, w, h);

    // 96 spokes: the 48 bands mirrored left/right, low bands at the top.
    const spokes = BANDS * 2;
    const lw = Math.max(1.5, ((2 * Math.PI * R) / spokes) * 0.5);
    const g = ctx.createRadialGradient(cx, cy, R, cx, cy, R + len);
    g.addColorStop(0, rgba(base));
    g.addColorStop(1, rgba(hi));
    ctx.strokeStyle = g;
    ctx.lineWidth = lw;
    ctx.lineCap = 'round';
    ctx.beginPath();
    for (let s = 0; s < spokes; s++) {
      const band = s < BANDS ? s : spokes - 1 - s;
      const a = -Math.PI / 2 + ((s + 0.5) / spokes) * Math.PI * 2;
      const l = Math.max(1, level[band] * len);
      const r0 = R + lw;
      ctx.moveTo(cx + Math.cos(a) * r0, cy + Math.sin(a) * r0);
      ctx.lineTo(cx + Math.cos(a) * (r0 + l), cy + Math.sin(a) * (r0 + l));
    }
    ctx.stroke();

    // Centre: the album art spinning slowly like a record, or an accent disc.
    const rr = R * (0.88 + bass * 0.06);
    ctx.save();
    ctx.beginPath();
    ctx.arc(cx, cy, rr, 0, Math.PI * 2);
    ctx.clip();
    if (art) {
      ctx.translate(cx, cy);
      ctx.rotate(spin);
      ctx.drawImage(art, -rr, -rr, rr * 2, rr * 2);
    } else {
      const disc = ctx.createRadialGradient(cx - rr * 0.3, cy - rr * 0.3, 0, cx, cy, rr);
      disc.addColorStop(0, rgba(hi, 0.55));
      disc.addColorStop(1, rgba(base, 0.18));
      ctx.fillStyle = disc;
      ctx.fillRect(cx - rr, cy - rr, rr * 2, rr * 2);
    }
    ctx.restore();
    ctx.strokeStyle = rgba(hi, 0.25 + bass * 0.6);
    ctx.lineWidth = 1.5 + bass * 3;
    ctx.beginPath();
    ctx.arc(cx, cy, rr, 0, Math.PI * 2);
    ctx.stroke();
  }

  $effect(() => {
    void style;
    kick();
  });

  $effect(() => {
    resize();
    const ro = new ResizeObserver(resize);
    ro.observe(wrap);
    const off = frames((f) => {
      target.set(f);
      loop.frame();
    });
    return () => {
      ro.disconnect();
      off();
      loop.stop();
    };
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
