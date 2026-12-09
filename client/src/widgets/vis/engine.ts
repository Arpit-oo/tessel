/**
 * Runs a visualizer on a canvas: band frames in, smoothing / peaks / beat out, one renderer
 * drawing on requestAnimationFrame.
 *
 * - Music: draws every animation frame (the host sends ~30 fps; smoothing fills the gaps).
 * - Silence (no loud frame for a moment, or no stream at all): a calm idle spectrum at a low
 *   frame rate; with reduced motion, one still frame and then nothing.
 * - Hidden page: nothing at all until it shows again.
 * - Colours: the theme as computed where the canvas sits (a card's own accent, candy ink, light
 *   or dark), re-read only when an attribute that can change them changes.
 * - Quality tier (`data-tier` on <html>): glow at tier 1 only, fewer particles and rows and a
 *   lower canvas resolution below it.
 */
import { plainColor, stylesMayChange, watchDpr } from '../DotMatrix';
import { css, parseColor, visPalette, type RGB, type VisColorMode } from './colors';
import { BANDS, BeatDetector, ease, idleBands, isQuiet, meanOf, PeakHold, smoothInto, split3 } from './dsp';
import { createRenderer, type Renderer, type VisEnv, type VisFrame, type VisStyleName } from './render';

/** No loud frame for this long: show the idle animation. */
const IDLE_AFTER_MS = 1400;
const IDLE_FPS = 24;
/** Canvas resolution cap per tier (device pixels per CSS pixel). */
const DPR_CAP = { 1: 1.5, 2: 1.25, 3: 1 } as const;

export interface VisOptions {
  style: VisStyleName;
  color: VisColorMode;
  caps: boolean;
  /** Album art colours (palette mode). */
  palette: readonly string[] | null;
  /** Radial: album art image. */
  art: CanvasImageSource | null;
}

export interface VisHandle {
  set(o: Partial<VisOptions>): void;
  /** Draw time per frame, ms (moving average and worst of the last second). */
  stats(): { avg: number; max: number; frames: number };
  destroy(): void;
}

export type FrameSource = (l: (bands: Float32Array) => void) => () => void;

export function visEngine(wrap: HTMLElement, canvas: HTMLCanvasElement, frames: FrameSource, init: VisOptions): VisHandle {
  const root = document.documentElement;
  const ctx = canvas.getContext('2d', { alpha: true, desynchronized: false })!;
  const reduce = window.matchMedia?.('(prefers-reduced-motion: reduce)');
  const opts: VisOptions = { ...init };

  const latest = new Float32Array(BANDS);
  const target = new Float32Array(BANDS);
  const level = new Float32Array(BANDS);
  const trail = new Float32Array(BANDS);
  const lmhRaw = new Float32Array(3);
  const peak = new PeakHold(BANDS);
  const beat = new BeatDetector();
  const frame: VisFrame = {
    t: 0, dt: 16, level, trail, peak: peak.value, lmh: new Float32Array(3), beat: 0, onset: 0, idle: true,
  };

  let renderer: Renderer = createRenderer(opts.style);
  const env: VisEnv = {
    w: 1, h: 1, dpr: 1,
    pal: visPalette({ accent: [124, 92, 255], text: [243, 243, 246], muted: [150, 150, 160], mode: 'accent' }),
    bandCss: [],
    glow: true, tier: 1, caps: opts.caps, motion: !reduce?.matches, art: opts.art,
  };
  env.bandCss = env.pal.bands.map((c) => css(c));

  let raf = 0;
  let lastDraw = 0;
  let lastLoud = -Infinity;
  let stillDrawn = false;
  let avg = 0;
  let max = 0;
  let maxAt = 0;
  let count = 0;

  // ── Theme ──
  const probe = (color: string) => {
    const el = document.createElement('i');
    el.setAttribute('aria-hidden', 'true');
    el.style.cssText = `position:absolute;width:0;height:0;overflow:hidden;pointer-events:none;color:${color}`;
    canvas.after(el);
    return el;
  };
  const probes = { accent: probe('var(--vis-ink, var(--accent))'), muted: probe('var(--muted)') };
  let seen = '';
  function restyle(force = false): void {
    const accent = plainColor(getComputedStyle(probes.accent).color);
    const text = plainColor(getComputedStyle(wrap).color);
    const muted = plainColor(getComputedStyle(probes.muted).color);
    const tier = Number(root.dataset.tier ?? '1') as 1 | 2 | 3;
    const key = `${accent}|${text}|${muted}|${tier}|${opts.color}|${opts.palette?.join(',')}`;
    if (!force && key === seen) return;
    seen = key;
    const rgb = (s: string, d: RGB) => parseColor(s) ?? d;
    env.pal = visPalette({
      accent: rgb(accent, [124, 92, 255]),
      text: rgb(text, [243, 243, 246]),
      muted: rgb(muted, [150, 150, 160]),
      mode: opts.color,
      palette: opts.palette,
    });
    env.bandCss = env.pal.bands.map((c) => css(c));
    const tierChanged = env.tier !== (tier || 1);
    env.tier = tier === 2 || tier === 3 ? tier : 1;
    env.glow = env.tier === 1;
    if (tierChanged) resize();
    renderer.layout(ctx, env);
    redraw();
  }

  // ── Size ──
  function resize(): void {
    const r = wrap.getBoundingClientRect();
    const dpr = Math.min(DPR_CAP[env.tier], window.devicePixelRatio || 1);
    const w = Math.max(1, r.width);
    const h = Math.max(1, r.height);
    const W = Math.round(w * dpr);
    const H = Math.round(h * dpr);
    if (W === canvas.width && H === canvas.height && w === env.w && h === env.h) return;
    env.w = w;
    env.h = h;
    env.dpr = dpr;
    canvas.width = W;
    canvas.height = H;
    renderer.layout(ctx, env);
    redraw();
  }

  // ── Loop ──
  function schedule(): void {
    if (!raf && !document.hidden) raf = requestAnimationFrame(tick);
  }
  /** Draw at least once more (resize, colours) even if idle and still. */
  function redraw(): void {
    stillDrawn = false;
    schedule();
  }

  function tick(now: number): void {
    raf = 0;
    if (document.hidden) return;
    const idle = now - lastLoud > IDLE_AFTER_MS;
    env.motion = !reduce?.matches;
    if (idle && !env.motion) {
      // Reduced motion and silence: one calm still frame, then stop until sound returns.
      if (stillDrawn) return;
      stillDrawn = true;
      idleBands(0, target);
      level.set(target);
      trail.set(target);
      peak.reset();
      frame.lmh.fill(0);
      step(now, 16, true);
      return;
    }
    if (idle && lastDraw && now - lastDraw < 1000 / IDLE_FPS - 3) {
      schedule();
      return;
    }
    const dt = lastDraw ? Math.min(100, Math.max(1, now - lastDraw)) : 16;
    step(now, dt, idle);
    schedule();
  }

  function step(now: number, dt: number, idle: boolean): void {
    lastDraw = now;
    frame.t += dt;
    frame.dt = dt;
    frame.idle = idle;
    if (idle) idleBands(frame.t, target);
    else target.set(latest);
    smoothInto(level, target, dt);
    smoothInto(trail, level, dt, 60, 650);
    peak.update(level, dt);
    split3(level, lmhRaw);
    for (let k = 0; k < 3; k++) frame.lmh[k] = ease(frame.lmh[k], lmhRaw[k], dt, 45, 280);
    frame.onset = idle ? 0 : beat.update(meanOf(target, 0, 7), dt);
    frame.beat = Math.max(frame.beat * Math.exp(-dt / 240), frame.onset);
    const t0 = performance.now();
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.globalAlpha = 1;
    ctx.globalCompositeOperation = 'source-over';
    ctx.clearRect(0, 0, canvas.width, canvas.height);
    renderer.draw(ctx, frame, env);
    const cost = performance.now() - t0;
    avg = count++ ? avg + (cost - avg) * 0.05 : cost;
    if (cost > max || now - maxAt > 1000) {
      max = cost;
      maxAt = now;
    }
  }

  // ── Wiring ──
  const ro = new ResizeObserver(resize);
  ro.observe(wrap);
  const unwatchDpr = watchDpr(window, resize);
  let pending = false;
  const mo = new MutationObserver((records) => {
    if (pending || !stylesMayChange(records, canvas, root)) return;
    pending = true;
    queueMicrotask(() => {
      pending = false;
      restyle();
    });
  });
  mo.observe(root, { attributes: true, subtree: true, attributeFilter: ['style', 'class', 'data-tier', 'data-scheme', 'data-tile-style'] });
  const onVisible = () => {
    if (!document.hidden) {
      lastDraw = 0;
      redraw();
    }
  };
  document.addEventListener('visibilitychange', onVisible);
  const onMotion = () => redraw();
  reduce?.addEventListener?.('change', onMotion);
  const off = frames((f) => {
    latest.set(f);
    if (!isQuiet(f)) {
      if (performance.now() - lastLoud > IDLE_AFTER_MS) beat.reset();
      lastLoud = performance.now();
    }
    schedule();
  });

  resize();
  restyle(true);
  schedule();

  return {
    set(o) {
      const styleChanged = o.style !== undefined && o.style !== opts.style;
      Object.assign(opts, o);
      env.caps = opts.caps;
      env.art = opts.art;
      if (styleChanged) {
        renderer = createRenderer(opts.style);
        renderer.layout(ctx, env);
      }
      if (o.color !== undefined || o.palette !== undefined) restyle();
      redraw();
    },
    stats: () => ({ avg, max, frames: count }),
    destroy() {
      if (raf) cancelAnimationFrame(raf);
      raf = 0;
      off();
      ro.disconnect();
      mo.disconnect();
      unwatchDpr();
      document.removeEventListener('visibilitychange', onVisible);
      reduce?.removeEventListener?.('change', onMotion);
      for (const el of Object.values(probes)) el.remove();
    },
  };
}
