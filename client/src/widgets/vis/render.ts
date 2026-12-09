/**
 * Visualizer styles: one renderer per style, each drawing the shared signal (smoothed levels,
 * peaks, low/mid/high energy, beat) on a Canvas 2D context.
 *
 * Budget: a few ms per frame on a Mali-G52 tablet at up to 1920×1200 device pixels. So: no
 * shadowBlur (glow is a wider, fainter stroke or a pre-baked sprite), paths batched into as
 * few fills/strokes as possible, gradients and sprites built in `layout` (size, colours or
 * tier changed) not per frame, and no per-frame allocations (scratch arrays are reused).
 *
 * Light cards (dark text): no additive blending and gentler glow, so nothing washes out.
 */
import { css, mix, type RGB, type VisPalette } from './colors';
import { BANDS, resample, sampleAt } from './dsp';
import { catmullRom, hashNoise, orbOutline, ParticlePool, project, RowHistory, type Camera, type PathSink } from './geom';

export type VisStyleName = 'bars' | 'mirror' | 'radial' | 'wave' | 'ring' | 'led' | 'peaks' | 'orb' | 'particles' | 'terrain';
export const VIS_STYLES: readonly VisStyleName[] = ['bars', 'mirror', 'radial', 'wave', 'ring', 'led', 'peaks', 'orb', 'particles', 'terrain'];

export interface VisEnv {
  /** CSS pixels. */
  w: number;
  h: number;
  dpr: number;
  pal: VisPalette;
  /** `pal.bands` as CSS strings. */
  bandCss: string[];
  /** Glow passes (quality tier 1 only). */
  glow: boolean;
  tier: 1 | 2 | 3;
  /** Bars: peak-hold caps. */
  caps: boolean;
  /** Spin, scroll and drift (off for reduced motion). */
  motion: boolean;
  /** Radial: album art for the centre. */
  art: CanvasImageSource | null;
}

export interface VisFrame {
  /** Animation clock, ms. */
  t: number;
  dt: number;
  /** Smoothed levels (48). */
  level: Float32Array;
  /** Same with a much slower release (echo lines). */
  trail: Float32Array;
  /** Peak-hold values (48). */
  peak: Float32Array;
  /** Smoothed bass, mid, treble. */
  lmh: Float32Array;
  /** Beat pulse: 1 on a beat, decaying. */
  beat: number;
  /** Strength of a beat detected this frame (0 = none). */
  onset: number;
  /** Silence: the calm idle spectrum is showing. */
  idle: boolean;
}

export interface Renderer {
  /** Size, colours or tier changed: rebuild cached gradients and sprites. */
  layout(ctx: CanvasRenderingContext2D, env: VisEnv): void;
  draw(ctx: CanvasRenderingContext2D, f: VisFrame, env: VisEnv): void;
}

// ── Shared helpers ────────────────────────────────────────────────────────────

const TAU = Math.PI * 2;
/** Scratch buffers shared by every renderer (drawing is single-threaded). */
const XS = new Float32Array(512);
const YS = new Float32Array(512);
/** Swallows a path (to compute points into XS/YS without drawing). */
const NOWHERE = { moveTo() {}, lineTo() {}, bezierCurveTo() {} };
const P2 = new Float32Array(2);
const bufs = new Map<number, Float32Array>();
/** A reusable array of length `n` (per length, so two of different sizes can be live). */
function buf(n: number, slot = 0): Float32Array {
  const k = n * 4 + slot;
  let b = bufs.get(k);
  if (!b) bufs.set(k, (b = new Float32Array(n)));
  return b;
}

const additive = (ctx: CanvasRenderingContext2D, env: VisEnv) => {
  ctx.globalCompositeOperation = env.pal.light ? 'source-over' : 'lighter';
};
const normal = (ctx: CanvasRenderingContext2D) => {
  ctx.globalCompositeOperation = 'source-over';
  ctx.globalAlpha = 1;
};
/** Glow strength: light cards get a soft tint, not a bloom. */
const glowK = (env: VisEnv) => (env.pal.light ? 0.45 : 1);
const smooth = (a: number, b: number, x: number) => {
  const t = Math.max(0, Math.min(1, (x - a) / (b - a)));
  return t * t * (3 - 2 * t);
};

/** Linear gradient along an axis through the band colours (`mirrored`: low bands in the middle). */
function bandGradient(
  ctx: CanvasRenderingContext2D,
  env: VisEnv,
  x0: number, y0: number, x1: number, y1: number,
  mirrored = false,
  alpha = 1,
): CanvasGradient {
  const g = ctx.createLinearGradient(x0, y0, x1, y1);
  const stops = 9;
  for (let i = 0; i < stops; i++) {
    const p = i / (stops - 1);
    const u = mirrored ? Math.abs(p - 0.5) * 2 : p;
    g.addColorStop(p, css(env.pal.bands[Math.round(u * (BANDS - 1))], alpha));
  }
  return g;
}

/** Conic gradient around (0, 0) through the band colours, mirrored left/right, low bands on top. */
function bandConic(ctx: CanvasRenderingContext2D, env: VisEnv, alpha = 1): CanvasGradient | null {
  if (typeof ctx.createConicGradient !== 'function') return null;
  const g = ctx.createConicGradient(-Math.PI / 2, 0, 0);
  const stops = 13;
  for (let i = 0; i < stops; i++) {
    const p = i / (stops - 1);
    const u = 1 - Math.abs(p - 0.5) * 2; // 0 at the top, 1 at the bottom
    g.addColorStop(p, css(env.pal.bands[Math.round(u * (BANDS - 1))], alpha));
  }
  return g;
}

const sprites = new Map<string, HTMLCanvasElement>();
/**
 * A soft round glow (and optionally a hot core) in `c`, 64 px, drawn scaled. Baked once per
 * colour; the cache is small (few colours per screen).
 */
function glowSprite(c: RGB, light: boolean, core = false): HTMLCanvasElement {
  const key = `${c.join(',')}|${light}|${core}`;
  let s = sprites.get(key);
  if (s) return s;
  if (sprites.size > 48) sprites.clear();
  s = document.createElement('canvas');
  s.width = s.height = 64;
  const g = s.getContext('2d')!;
  const rg = g.createRadialGradient(32, 32, 0, 32, 32, 32);
  if (core) {
    rg.addColorStop(0, light ? css(c, 1) : css(mix(c, [255, 255, 255], 0.7), 1));
    rg.addColorStop(0.18, css(c, light ? 0.9 : 0.85));
    rg.addColorStop(0.42, css(c, light ? 0.25 : 0.3));
    rg.addColorStop(1, css(c, 0));
  } else {
    rg.addColorStop(0, css(c, light ? 0.5 : 0.75));
    rg.addColorStop(0.4, css(c, light ? 0.18 : 0.28));
    rg.addColorStop(1, css(c, 0));
  }
  g.fillStyle = rg;
  g.fillRect(0, 0, 64, 64);
  sprites.set(key, s);
  return s;
}

/** Tall boxes draw rotated: bands run bottom → top and magnitude grows to the right. */
function axisBox(ctx: CanvasRenderingContext2D, env: VisEnv): { L: number; D: number } {
  const { w, h, dpr } = env;
  if (h > w * 1.15) {
    ctx.setTransform(0, -dpr, -dpr, 0, w * dpr, h * dpr);
    return { L: h, D: w };
  }
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  return { L: w, D: h };
}

/** How many bars fit: 48, 24 or 16 (never thinner than `minSlot` px). */
function barCount(span: number, minSlot: number): number {
  if (span / BANDS >= minSlot) return BANDS;
  if (span / 24 >= minSlot * 0.8) return 24;
  return 16;
}

// ── Bars ──────────────────────────────────────────────────────────────────────

class Bars implements Renderer {
  #grad: CanvasGradient | string = '';
  #key = '';
  layout(): void {
    this.#key = '';
  }
  draw(ctx: CanvasRenderingContext2D, f: VisFrame, env: VisEnv): void {
    const { L, D } = axisBox(ctx, env);
    const pal = env.pal;
    const pad = Math.max(6, L * 0.04);
    const n = barCount(L - pad * 2, 6);
    const v = resample(f.level, buf(n, 0));
    const pk = resample(f.peak, buf(n, 1));
    const slot = (L - pad * 2) / n;
    const bw = Math.max(1.5, slot * 0.62);
    const top = D * 0.1;
    const floor = D - Math.max(6, D * 0.1);
    const span = floor - top;
    const key = `${L}|${D}|${pal.base}`;
    if (key !== this.#key) {
      this.#key = key;
      const g = ctx.createLinearGradient(0, floor, 0, top);
      g.addColorStop(0, css(pal.deep));
      g.addColorStop(0.55, css(pal.base));
      g.addColorStop(1, css(pal.hi));
      this.#grad = g;
    }
    const r = bw / 2;
    if (env.glow) {
      additive(ctx, env);
      ctx.globalAlpha = 0.17 * glowK(env);
      const gw = bw * 2.1;
      if (pal.uniform) {
        ctx.fillStyle = css(pal.base);
        ctx.beginPath();
        for (let i = 0; i < n; i++) {
          const bh = Math.max(2, v[i] * span) + bw * 0.5;
          ctx.roundRect(pad + i * slot + (slot - gw) / 2, floor - bh, gw, bh, gw / 2);
        }
        ctx.fill();
      } else {
        for (let i = 0; i < n; i++) {
          ctx.fillStyle = env.bandCss[Math.round((i / (n - 1)) * (BANDS - 1))];
          const bh = Math.max(2, v[i] * span) + bw * 0.5;
          ctx.beginPath();
          ctx.roundRect(pad + i * slot + (slot - gw) / 2, floor - bh, gw, bh, gw / 2);
          ctx.fill();
        }
      }
      normal(ctx);
    }
    if (pal.uniform) {
      ctx.fillStyle = this.#grad;
      ctx.beginPath();
      for (let i = 0; i < n; i++) {
        const bh = Math.max(2, v[i] * span);
        ctx.roundRect(pad + i * slot + (slot - bw) / 2, floor - bh, bw, bh, Math.min(r, bh / 2));
      }
      ctx.fill();
    } else {
      for (let i = 0; i < n; i++) {
        ctx.fillStyle = env.bandCss[Math.round((i / (n - 1)) * (BANDS - 1))];
        const bh = Math.max(2, v[i] * span);
        ctx.beginPath();
        ctx.roundRect(pad + i * slot + (slot - bw) / 2, floor - bh, bw, bh, Math.min(r, bh / 2));
        ctx.fill();
      }
    }
    // Reflection: a short, faint copy under the floor line.
    const refl = Math.min(D - floor - 2, span * 0.18);
    if (refl > 3) {
      ctx.globalAlpha = pal.light ? 0.1 : 0.14;
      ctx.fillStyle = css(pal.base);
      ctx.beginPath();
      for (let i = 0; i < n; i++) {
        const bh = Math.min(refl, v[i] * span * 0.2);
        if (bh > 0.5) ctx.rect(pad + i * slot + (slot - bw) / 2, floor + 3, bw, bh);
      }
      ctx.fill();
      ctx.globalAlpha = 1;
    }
    if (env.caps) {
      const ch = Math.max(2, Math.min(3.5, bw * 0.35));
      ctx.fillStyle = css(pal.hi, 0.95);
      ctx.beginPath();
      for (let i = 0; i < n; i++) {
        if (pk[i] < 0.02) continue;
        const y = floor - Math.max(2, pk[i] * span) - ch - 2.5;
        ctx.roundRect(pad + i * slot + (slot - bw) / 2, y, bw, ch, ch / 2);
      }
      ctx.fill();
    }
    ctx.fillStyle = css(pal.base, 0.28);
    ctx.fillRect(pad, floor + 1.5, L - pad * 2, 1);
  }
}

// ── Mirror ────────────────────────────────────────────────────────────────────

class Mirror implements Renderer {
  #grad: CanvasGradient | null = null;
  #key = '';
  layout(): void {
    this.#key = '';
  }
  draw(ctx: CanvasRenderingContext2D, f: VisFrame, env: VisEnv): void {
    const { L, D } = axisBox(ctx, env);
    const pal = env.pal;
    const pad = Math.max(6, L * 0.03);
    const half = (L - pad * 2) / 2;
    const n = barCount(half, 5);
    const v = resample(f.level, buf(n, 0));
    const slot = half / n;
    const bw = Math.max(1.5, slot * 0.58);
    const mid = D / 2;
    const span = D * 0.44;
    const cx = L / 2;
    const key = `${L}|${D}|${pal.base}|${pal.uniform}`;
    if (key !== this.#key || !this.#grad) {
      this.#key = key;
      if (pal.uniform) {
        const g = ctx.createLinearGradient(0, mid - span, 0, mid + span);
        g.addColorStop(0, css(pal.hi, 0.95));
        g.addColorStop(0.5, css(pal.base));
        g.addColorStop(1, css(pal.hi, 0.95));
        this.#grad = g;
      } else {
        this.#grad = bandGradient(ctx, env, pad, 0, L - pad, 0, true);
      }
    }
    for (let pass = env.glow ? 0 : 1; pass < 2; pass++) {
      if (pass === 0) {
        additive(ctx, env);
        ctx.globalAlpha = 0.16 * glowK(env);
      }
      ctx.fillStyle = this.#grad;
      const gw = pass === 0 ? bw * 2 : bw;
      ctx.beginPath();
      for (let i = 0; i < n; i++) {
        const bh = Math.max(1, v[i] * span);
        const off = (i + 0.5) * slot - gw / 2;
        // Low bands in the middle, spreading out to both sides.
        ctx.roundRect(cx + off, mid - bh, gw, bh * 2, gw / 2);
        ctx.roundRect(cx - off - gw, mid - bh, gw, bh * 2, gw / 2);
      }
      ctx.fill();
      normal(ctx);
    }
    ctx.fillStyle = css(pal.hi, 0.35);
    ctx.fillRect(pad, mid - 0.5, L - pad * 2, 1);
  }
}

// ── Radial (spokes around the album art) ─────────────────────────────────────

class Radial implements Renderer {
  #spin = 0;
  layout(): void {}
  draw(ctx: CanvasRenderingContext2D, f: VisFrame, env: VisEnv): void {
    const { w, h, dpr, pal } = env;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    const cx = w / 2;
    const cy = h / 2;
    const m = Math.min(w, h);
    const R = m * 0.24;
    const len = m * 0.2;
    const bass = f.lmh[0];
    if (env.motion && env.art && !f.idle) this.#spin += f.dt * 0.00012;

    // Halo pulses with the bass (a sprite, not a full-canvas gradient).
    const hs = (R + len * 1.2) * 2;
    ctx.globalAlpha = (0.25 + bass * 0.6) * glowK(env);
    ctx.drawImage(glowSprite(pal.base, pal.light), cx - hs / 2, cy - hs / 2, hs, hs);
    ctx.globalAlpha = 1;

    // 96 spokes: the 48 bands mirrored left/right, low bands at the top.
    const spokes = BANDS * 2;
    const lw = Math.max(1.5, ((TAU * R) / spokes) * 0.5);
    const g = ctx.createRadialGradient(cx, cy, R, cx, cy, R + len);
    g.addColorStop(0, css(pal.base));
    g.addColorStop(1, css(pal.hi));
    ctx.strokeStyle = pal.uniform ? g : (bandConicAt(ctx, env, cx, cy) ?? g);
    ctx.lineWidth = lw;
    ctx.lineCap = 'round';
    ctx.beginPath();
    for (let s = 0; s < spokes; s++) {
      const band = s < BANDS ? s : spokes - 1 - s;
      const a = -Math.PI / 2 + ((s + 0.5) / spokes) * TAU;
      const l = Math.max(1, f.level[band] * len);
      const r0 = R + lw;
      const c = Math.cos(a);
      const sn = Math.sin(a);
      ctx.moveTo(cx + c * r0, cy + sn * r0);
      ctx.lineTo(cx + c * (r0 + l), cy + sn * (r0 + l));
    }
    ctx.stroke();

    // Centre: the album art spinning slowly like a record, or an accent disc.
    const rr = R * (0.88 + bass * 0.06);
    ctx.save();
    ctx.beginPath();
    ctx.arc(cx, cy, rr, 0, TAU);
    ctx.clip();
    if (env.art) {
      ctx.translate(cx, cy);
      ctx.rotate(this.#spin);
      ctx.drawImage(env.art, -rr, -rr, rr * 2, rr * 2);
    } else {
      const disc = ctx.createRadialGradient(cx - rr * 0.3, cy - rr * 0.3, 0, cx, cy, rr);
      disc.addColorStop(0, css(pal.hi, 0.55));
      disc.addColorStop(1, css(pal.base, 0.18));
      ctx.fillStyle = disc;
      ctx.fillRect(cx - rr, cy - rr, rr * 2, rr * 2);
    }
    ctx.restore();
    ctx.strokeStyle = css(pal.hi, 0.25 + bass * 0.6);
    ctx.lineWidth = 1.5 + bass * 3;
    ctx.beginPath();
    ctx.arc(cx, cy, rr, 0, TAU);
    ctx.stroke();
  }
}

/** Band-coloured conic gradient centred at (cx, cy) in the current transform. */
function bandConicAt(ctx: CanvasRenderingContext2D, env: VisEnv, cx: number, cy: number): CanvasGradient | null {
  if (typeof ctx.createConicGradient !== 'function') return null;
  const g = ctx.createConicGradient(-Math.PI / 2, cx, cy);
  for (let i = 0; i < 13; i++) {
    const p = i / 12;
    const u = 1 - Math.abs(p - 0.5) * 2;
    g.addColorStop(p, env.bandCss[Math.round((1 - u) * (BANDS - 1))]);
  }
  return g;
}

// ── Wave ──────────────────────────────────────────────────────────────────────

/**
 * Oscilloscope curves: the spectrum traced as a smooth line from the edges (treble) to the
 * centre (bass) and back, mirrored above and below a centre line. Three layers: a slow echo,
 * a faint peak trace, and the bright main line, all with a soft fill between.
 */
class Wave implements Renderer {
  #fill: CanvasGradient | null = null;
  #line: CanvasGradient | string = '';
  #key = '';
  layout(): void {
    this.#key = '';
  }
  #trace(ctx: PathSink, src: Float32Array, n: number, env: VisEnv, mid: number, amp: number, t: number, sign: number, wob: number, join = false): void {
    const pad = Math.max(4, env.w * 0.02);
    const N = n * 2;
    const v = resample(src, buf(n, 2));
    const span = env.w - pad * 2;
    for (let k = 0; k < N; k++) {
      const band = k < n ? n - 1 - k : k - n;
      const x01 = k / (N - 1);
      const edge = smooth(0, 0.12, x01) * smooth(0, 0.12, 1 - x01);
      const ripple = 1 + wob * Math.sin(t * 0.0042 + k * 0.62) * 0.18;
      XS[k] = pad + x01 * span;
      // Soft-limit to the box: loud passages flatten out near the edge instead of clipping.
      const lim = mid - 3;
      const d = 0.6 + v[band] * amp * edge * ripple;
      YS[k] = mid - sign * (d < lim * 0.7 ? d : lim * 0.7 + (lim * 0.3) * Math.tanh((d - lim * 0.7) / (lim * 0.3)));
    }
    catmullRom(ctx, XS, YS, N, false, join);
  }
  draw(ctx: CanvasRenderingContext2D, f: VisFrame, env: VisEnv): void {
    const { w, h, dpr, pal } = env;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    const mid = h / 2;
    const amp = h * 0.42;
    const n = w > 420 ? 32 : w > 200 ? 24 : 16;
    const t = env.motion ? f.t : 0;
    const key = `${w}|${h}|${pal.base}|${pal.uniform}`;
    if (key !== this.#key || !this.#fill) {
      this.#key = key;
      const g = ctx.createLinearGradient(0, mid - amp, 0, mid + amp);
      g.addColorStop(0, css(pal.base, pal.light ? 0.22 : 0.3));
      g.addColorStop(0.5, css(pal.base, 0.02));
      g.addColorStop(1, css(pal.base, pal.light ? 0.22 : 0.3));
      this.#fill = g;
      this.#line = pal.uniform ? css(pal.base) : bandGradient(ctx, env, 0, 0, w, 0, true);
    }
    ctx.lineJoin = 'round';
    ctx.lineCap = 'round';
    const lw = Math.max(1.6, Math.min(3, h * 0.012));

    // Echo: the slow-release trace, larger and faint.
    ctx.beginPath();
    this.#trace(ctx, f.trail, n, env, mid, amp * 1.08, t + 900, 1, 1.4);
    this.#trace(ctx, f.trail, n, env, mid, amp * 1.08, t + 900, -1, 1.4);
    ctx.strokeStyle = this.#line;
    ctx.globalAlpha = 0.32;
    ctx.lineWidth = lw * 0.8;
    ctx.stroke();

    // Peak trace: thin and faint.
    ctx.beginPath();
    this.#trace(ctx, f.peak, n, env, mid, amp, t, 1, 0);
    this.#trace(ctx, f.peak, n, env, mid, amp, t, -1, 0);
    ctx.globalAlpha = 0.22;
    ctx.lineWidth = 1;
    ctx.strokeStyle = css(pal.hi);
    ctx.stroke();
    ctx.globalAlpha = 1;

    // Fill between the main traces (top curve, then bottom curve back).
    ctx.beginPath();
    this.#trace(ctx, f.level, n, env, mid, amp, t, 1, 1);
    // Bottom, right to left: trace into the scratch arrays and walk them backwards.
    this.#trace(NOWHERE, f.level, n, env, mid, amp, t, -1, 1);
    reverseInPlace(XS, YS, n * 2);
    catmullRom(ctx, XS, YS, n * 2, false, true);
    ctx.closePath();
    ctx.fillStyle = this.#fill!;
    ctx.fill();

    // Main line: glow passes, then the bright core.
    ctx.beginPath();
    this.#trace(ctx, f.level, n, env, mid, amp, t, 1, 1);
    this.#trace(ctx, f.level, n, env, mid, amp, t, -1, 1);
    ctx.strokeStyle = this.#line;
    if (env.glow) {
      additive(ctx, env);
      ctx.globalAlpha = 0.1 * glowK(env);
      ctx.lineWidth = lw * 6;
      ctx.stroke();
      ctx.globalAlpha = 0.22 * glowK(env);
      ctx.lineWidth = lw * 2.6;
      ctx.stroke();
      normal(ctx);
    }
    ctx.lineWidth = lw;
    ctx.stroke();
    if (!pal.light) {
      // White-hot core on dark cards.
      ctx.globalAlpha = 0.55;
      ctx.strokeStyle = css(pal.hi);
      ctx.lineWidth = Math.max(0.8, lw * 0.4);
      ctx.stroke();
      ctx.globalAlpha = 1;
    }
    // Centre line.
    ctx.fillStyle = css(pal.hi, 0.18);
    ctx.fillRect(w * 0.02, mid - 0.5, w * 0.96, 1);
  }
}

/** Straight segments through dense points (cheaper to fill and stroke than Béziers). */
function polyline(ctx: PathSink, xs: Float32Array, ys: Float32Array, n: number): void {
  ctx.moveTo(xs[0], ys[0]);
  for (let i = 1; i < n; i++) ctx.lineTo(xs[i], ys[i]);
}

function reverseInPlace(xs: Float32Array, ys: Float32Array, n: number): void {
  for (let i = 0, j = n - 1; i < j; i++, j--) {
    let t = xs[i];
    xs[i] = xs[j];
    xs[j] = t;
    t = ys[i];
    ys[i] = ys[j];
    ys[j] = t;
  }
}

// ── Ring ──────────────────────────────────────────────────────────────────────

/**
 * Circular spectrum: thick bars reaching both outward and inward from a ring that swells with
 * the bass and turns slowly, a glowing core whose size follows the bass, and a dot riding
 * each bar's peak. (Radial is thin spokes outward around the album art.)
 */
class Ring implements Renderer {
  #spin = 0;
  #unitGrad: CanvasGradient | null = null;
  #coreGrad: CanvasGradient | null = null;
  #conic: CanvasGradient | null = null;
  #key = '';
  layout(): void {
    this.#key = '';
  }
  draw(ctx: CanvasRenderingContext2D, f: VisFrame, env: VisEnv): void {
    const { w, h, dpr, pal } = env;
    const key = `${pal.base}|${pal.uniform}|${pal.light}`;
    if (key !== this.#key) {
      this.#key = key;
      // Unit-space gradients (drawn under a scale), so they're built once, not per frame.
      const g = ctx.createRadialGradient(0, 0, 0.5, 0, 0, 1.75);
      g.addColorStop(0, css(pal.deep));
      g.addColorStop(0.4, css(pal.base));
      g.addColorStop(1, css(pal.hi));
      this.#unitGrad = g;
      const c = ctx.createRadialGradient(-0.15, -0.2, 0, 0, 0, 1);
      c.addColorStop(0, css(pal.light ? pal.base : pal.hi, pal.light ? 0.55 : 0.85));
      c.addColorStop(0.45, css(pal.base, pal.light ? 0.3 : 0.45));
      c.addColorStop(1, css(pal.base, 0));
      this.#coreGrad = c;
      this.#conic = pal.uniform ? null : bandConic(ctx, env);
    }
    const cx = w / 2;
    const cy = h / 2;
    const m = Math.min(w, h);
    const bass = f.lmh[0];
    if (env.motion) this.#spin += f.dt * 0.00009 * (0.35 + bass * 1.6);
    const R = m * 0.23 * (1 + bass * 0.12 + f.beat * 0.05);
    const outLen = m * 0.165;
    const inLen = R * 0.36;
    const nb = m > 220 ? BANDS : 24;
    const v = resample(f.level, buf(nb, 0));
    const pk = resample(f.peak, buf(nb, 1));
    const S = nb * 2;

    // Everything in unit space around the centre: radius 1 = the ring.
    ctx.setTransform(dpr * R, 0, 0, dpr * R, dpr * cx, dpr * cy);
    ctx.rotate(this.#spin);

    // Core glow (sprite).
    const halo = 2.6 + bass * 0.8;
    ctx.globalAlpha = (0.22 + bass * 0.45 + f.beat * 0.2) * glowK(env);
    ctx.drawImage(glowSprite(pal.base, pal.light), -halo, -halo, halo * 2, halo * 2);
    ctx.globalAlpha = 1;

    const unit = 1 / R;
    const bwPx = Math.max(1.6, ((TAU * R) / S) * 0.56);
    ctx.lineCap = 'round';
    ctx.beginPath();
    for (let s = 0; s < S; s++) {
      const band = s < nb ? s : S - 1 - s;
      const a = -Math.PI / 2 + ((s + 0.5) / S) * TAU;
      const c = Math.cos(a);
      const sn = Math.sin(a);
      const o = 1 + (2 + v[band] * outLen) * unit;
      const i = 1 - (1.5 + v[band] * inLen) * unit;
      ctx.moveTo(c * i, sn * i);
      ctx.lineTo(c * o, sn * o);
    }
    const stroke = this.#conic ?? this.#unitGrad!;
    if (env.glow) {
      additive(ctx, env);
      ctx.globalAlpha = 0.16 * glowK(env);
      ctx.lineWidth = bwPx * 2.4 * unit;
      ctx.strokeStyle = stroke;
      ctx.stroke();
      normal(ctx);
    }
    ctx.lineWidth = bwPx * unit;
    ctx.strokeStyle = stroke;
    ctx.stroke();

    // The bass-sized core, clear of the inner bar ends.
    const core = 0.3 + bass * 0.24 + f.beat * 0.06;
    ctx.fillStyle = this.#coreGrad!;
    ctx.beginPath();
    ctx.arc(0, 0, core, 0, TAU);
    ctx.fill();
    if (!pal.light) {
      // Hot centre: grows and brightens on the kick.
      const hs = core * (1.6 + f.beat * 0.8);
      ctx.globalCompositeOperation = 'lighter';
      ctx.globalAlpha = 0.3 + bass * 0.4 + f.beat * 0.3;
      ctx.drawImage(glowSprite(pal.hi, false, true), -hs, -hs, hs * 2, hs * 2);
      normal(ctx);
    }

    // Peak dots riding outside each bar.
    ctx.fillStyle = css(pal.hi, 0.9);
    ctx.beginPath();
    const dr = Math.max(1.1, bwPx * 0.42) * unit;
    for (let s = 0; s < S; s++) {
      const band = s < nb ? s : S - 1 - s;
      if (pk[band] < 0.03) continue;
      const a = -Math.PI / 2 + ((s + 0.5) / S) * TAU;
      const r = 1 + (2 + pk[band] * outLen + bwPx * 1.4) * unit;
      const x = Math.cos(a) * r;
      const y = Math.sin(a) * r;
      ctx.moveTo(x + dr, y);
      ctx.arc(x, y, dr, 0, TAU);
    }
    ctx.fill();

    // The ring itself.
    ctx.strokeStyle = css(pal.hi, 0.35 + bass * 0.5);
    ctx.lineWidth = (1.2 + f.beat * 2) * unit;
    ctx.beginPath();
    ctx.arc(0, 0, 1, 0, TAU);
    ctx.stroke();
  }
}

// ── LED ───────────────────────────────────────────────────────────────────────

const LED_DOT = 0.7;

/**
 * Dot-matrix spectrum in the dot clock's look: a full field of faint dots, columns of lit dots
 * (each with a tight glow and a hot centre on dark cards) and a falling peak dot per column.
 * Lit columns are cut from one pre-baked "everything lit" sheet: one drawImage per column.
 */
class Led implements Renderer {
  #field: HTMLCanvasElement | null = null;
  #sheet: HTMLCanvasElement | null = null;
  #g = { cols: 0, rows: 0, P: 0, ox: 0, oy: 0 };
  #key = '';
  layout(): void {
    this.#key = '';
  }
  #bake(env: VisEnv): void {
    const { w, h, dpr, pal } = env;
    const W = Math.round(w * dpr);
    const H = Math.round(h * dpr);
    const pad = Math.max(4, Math.min(w, h) * 0.06) * dpr;
    let cols = 16;
    for (const c of [48, 32, 24, 16, 12]) {
      if ((W - pad * 2) / c >= 6.5 * dpr) {
        cols = c;
        break;
      }
      cols = c;
    }
    let P = Math.floor((W - pad * 2) / cols);
    // Keep dots round and at least 6 rows tall; tall cards get more rows, not bigger dots.
    P = Math.max(3, Math.min(P, Math.floor((H - pad * 2) / 6), Math.round(30 * dpr)));
    if (cols * P > W - pad) cols = Math.max(8, Math.floor((W - pad) / P));
    const rows = Math.max(4, Math.floor((H - pad * 2) / P));
    const ox = Math.round((W - cols * P) / 2);
    const oy = Math.round((H - rows * P) / 2);
    this.#g = { cols, rows, P, ox, oy };

    const r = (P * LED_DOT) / 2;
    const field = document.createElement('canvas');
    field.width = W;
    field.height = H;
    const fc = field.getContext('2d')!;
    fc.fillStyle = css(pal.text, pal.light ? 0.1 : 0.075);
    fc.beginPath();
    for (let y = 0; y < rows; y++)
      for (let x = 0; x < cols; x++) {
        const cx = ox + (x + 0.5) * P;
        const cy = oy + (y + 0.5) * P;
        fc.moveTo(cx + r, cy);
        fc.arc(cx, cy, r, 0, TAU);
      }
    fc.fill();
    this.#field = field;

    // Every dot lit, colour by height (and band, for rainbow/palette). Each distinct colour is
    // painted once as a one-dot sprite, then stamped: a few dozen gradients, not thousands.
    const sheet = document.createElement('canvas');
    sheet.width = cols * P;
    sheet.height = rows * P;
    const sc = sheet.getContext('2d')!;
    const dots = new Map<string, HTMLCanvasElement>();
    const dot = (c: RGB) => {
      const key = c.join(',');
      let d = dots.get(key);
      if (d) return d;
      d = document.createElement('canvas');
      d.width = d.height = P;
      const dc = d.getContext('2d')!;
      const m = P / 2;
      if (env.glow) {
        const g = dc.createRadialGradient(m, m, r * 0.8, m, m, m);
        g.addColorStop(0, css(c, pal.light ? 0.3 : 0.55));
        g.addColorStop(1, css(c, 0));
        dc.fillStyle = g;
        dc.fillRect(0, 0, P, P);
      }
      dc.fillStyle = css(c);
      dc.beginPath();
      dc.arc(m, m, r, 0, TAU);
      dc.fill();
      if (!pal.light && r >= 2.5) {
        // A hot centre, like the die inside an LED lens.
        const hot = dc.createRadialGradient(m, m, 0, m, m, r);
        hot.addColorStop(0, 'rgba(255,255,255,0.5)');
        hot.addColorStop(0.5, 'rgba(255,255,255,0.12)');
        hot.addColorStop(1, 'rgba(255,255,255,0)');
        dc.fillStyle = hot;
        dc.beginPath();
        dc.arc(m, m, r, 0, TAU);
        dc.fill();
      }
      dots.set(key, d);
      return d;
    };
    for (let x = 0; x < cols; x++) {
      const band = pal.bands[Math.round((x / Math.max(1, cols - 1)) * (BANDS - 1))];
      for (let y = 0; y < rows; y++) {
        const up = 1 - y / Math.max(1, rows - 1); // 0 bottom .. 1 top
        // Quantised so neighbouring rows share sprites.
        const k = Math.round(up * 8) / 8;
        const c = pal.uniform
          ? mix(pal.base, pal.hi, k < 0.6 ? 0 : ((k - 0.6) / 0.4) * 0.75)
          : mix(band, pal.light ? pal.text : [255, 255, 255], k > 0.8 ? (k - 0.8) * 1.2 : 0);
        sc.drawImage(dot(c), x * P, y * P);
      }
    }
    this.#sheet = sheet;
  }
  draw(ctx: CanvasRenderingContext2D, f: VisFrame, env: VisEnv): void {
    const key = `${env.w}|${env.h}|${env.dpr}|${env.pal.base}|${env.pal.bands[7]}|${env.glow}|${env.pal.light}`;
    if (key !== this.#key) {
      this.#key = key;
      this.#bake(env);
    }
    const { cols, rows, P, ox, oy } = this.#g;
    const sheet = this.#sheet;
    if (!sheet || !this.#field) return;
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.drawImage(this.#field, 0, 0);
    const v = resample(f.level, buf(cols, 0));
    const pk = resample(f.peak, buf(cols, 1));
    if (!env.pal.light) ctx.globalCompositeOperation = 'lighter';
    for (let x = 0; x < cols; x++) {
      const lit = Math.min(rows, v[x] * rows * 1.05);
      const k = Math.floor(lit);
      const sx = x * P;
      if (k > 0) ctx.drawImage(sheet, sx, (rows - k) * P, P, k * P, ox + sx, oy + (rows - k) * P, P, k * P);
      const frac = lit - k;
      if (frac > 0.04 && k < rows) {
        const sy = (rows - k - 1) * P;
        ctx.globalAlpha = frac;
        ctx.drawImage(sheet, sx, sy, P, P, ox + sx, oy + sy, P, P);
        ctx.globalAlpha = 1;
      }
      // Peak dot: held above the column, then falling.
      const pr = Math.min(rows, Math.round(pk[x] * rows * 1.05));
      if (pr > k + 1) {
        const sy = (rows - pr) * P;
        ctx.globalAlpha = 0.95;
        ctx.drawImage(sheet, sx, sy, P, P, ox + sx, oy + sy, P, P);
        ctx.globalAlpha = 1;
      }
    }
    ctx.globalCompositeOperation = 'source-over';
  }
}

// ── Peaks (ridgelines) ───────────────────────────────────────────────────────

const PEAK_MS = 75;
const PEAK_PTS = 72;

/**
 * "Unknown Pleasures": the last couple of seconds as stacked ridgelines, newest at the bottom,
 * scrolling up. Each ridge erases what's behind it (destination-out), so nearer lines hide the
 * ones behind like the album cover; the card's own background shows through.
 */
class Peaks implements Renderer {
  #hist = new RowHistory(26, PEAK_PTS);
  #acc = 0;
  #seed = 1;
  #line: CanvasGradient | null = null;
  #key = '';
  layout(): void {
    this.#key = '';
  }
  #push(level: Float32Array): void {
    const row = this.#hist.push();
    const seed = (this.#seed = (this.#seed + 7919) | 0);
    for (let i = 0; i < PEAK_PTS; i++) {
      const x = i / (PEAK_PTS - 1);
      const u = Math.abs(x - 0.5) * 2; // 0 centre .. 1 edge
      const win = 1 - smooth(0.22, 0.82, u);
      const s = sampleAt(level, u * 0.8);
      const n1 = hashNoise(seed + i);
      const n2 = hashNoise(seed * 3 + i * 13);
      row[i] = Math.max(0, s * win * (0.62 + 0.55 * n1 * n1) + 0.012 * n2 * (0.3 + win));
    }
    // Soften single-point spikes a touch.
    let prev = row[0];
    for (let i = 1; i < PEAK_PTS - 1; i++) {
      const cur = row[i];
      row[i] = prev * 0.2 + cur * 0.6 + row[i + 1] * 0.2;
      prev = cur;
    }
  }
  draw(ctx: CanvasRenderingContext2D, f: VisFrame, env: VisEnv): void {
    const { w, h, dpr, pal } = env;
    const rows = env.tier === 1 ? 22 : 16;
    if (this.#hist.count === 0) for (let i = 0; i < rows; i++) this.#push(f.level);
    const every = f.idle ? PEAK_MS * 2 : PEAK_MS;
    if (env.motion) this.#acc += f.dt;
    while (this.#acc >= every) {
      this.#acc -= every;
      this.#push(f.level);
    }
    const phase = env.motion ? this.#acc / every : 0;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    const key = `${w}|${pal.base}|${pal.uniform}`;
    if (key !== this.#key) {
      this.#key = key;
      this.#line = pal.uniform ? null : bandGradient(ctx, env, w * 0.1, 0, w * 0.9, 0, true);
    }
    const bottom = h - Math.max(6, h * 0.07);
    // The back row's peaks must stay inside the box: room above it scales with the amplitude.
    const amp = Math.min(((bottom - h * 0.12) / (rows - 1)) * 6.5, h * 0.3, w * 0.4);
    const top = Math.max(h * 0.1, amp * 0.92 + 4);
    const gap = (bottom - top) / (rows - 1);
    const lw = Math.max(1.1, Math.min(2.2, gap * 0.22));
    ctx.lineJoin = 'round';
    for (let j = rows - 1; j >= 0; j--) {
      const age = j + phase;
      const y = bottom - age * gap;
      const depth = age / rows; // 0 front .. 1 back
      const half = (w * 0.42) * (1 - depth * 0.14);
      const cx = w / 2;
      const row = this.#hist.row(j);
      for (let i = 0; i < PEAK_PTS; i++) {
        XS[i] = cx - half + (i / (PEAK_PTS - 1)) * half * 2;
        YS[i] = y - Math.min(1.2, row[i]) * amp * (1 - depth * 0.25);
      }
      // Occlusion: erase everything under this ridge (behind it), fully.
      ctx.globalAlpha = 1;
      ctx.fillStyle = '#000';
      ctx.globalCompositeOperation = 'destination-out';
      ctx.beginPath();
      polyline(ctx, XS, YS, PEAK_PTS);
      ctx.lineTo(XS[PEAK_PTS - 1], y + gap * 0.6);
      ctx.lineTo(XS[0], y + gap * 0.6);
      ctx.closePath();
      ctx.fill();
      ctx.globalCompositeOperation = 'source-over';
      // Fade in at the top, fade with depth.
      let a = 1 - depth * 0.6;
      if (j === rows - 1) a *= 1 - phase;
      ctx.beginPath();
      // Big cards: a smooth curve (the faceting would show); small ones: straight segments.
      if (w > 560) catmullRom(ctx, XS, YS, PEAK_PTS);
      else polyline(ctx, XS, YS, PEAK_PTS);
      const c = mix(pal.hi, pal.muted, Math.min(1, depth * 1.3));
      ctx.strokeStyle = this.#line && depth < 0.5 ? this.#line : css(c);
      if (env.glow && j < 4) {
        additive(ctx, env);
        ctx.globalAlpha = Math.max(0, a) * 0.18 * glowK(env);
        ctx.lineWidth = lw * 4;
        ctx.stroke();
        ctx.globalCompositeOperation = 'source-over';
      }
      ctx.globalAlpha = Math.max(0, a);
      ctx.lineWidth = j === 0 ? lw * 1.25 : lw;
      ctx.stroke();
    }
    normal(ctx);
  }
}

// ── Orb ───────────────────────────────────────────────────────────────────────

const ORB_PTS = 72;

/**
 * A soft blob: a halo, a darker shadow blob behind, the main body (radial gradient, lit from
 * the top left) whose size follows the bass and whose outline wobbles with mids and treble,
 * a bright inner core, and three droplets orbiting at a treble-driven distance.
 */
class Orb implements Renderer {
  #body: CanvasGradient | CanvasPattern | null = null;
  #conic: CanvasGradient | null = null;
  #shine: CanvasGradient | null = null;
  #key = '';
  #rad = new Float32Array(ORB_PTS);
  #spin = 0;
  layout(): void {
    this.#key = '';
  }
  #blob(ctx: CanvasRenderingContext2D, f: VisFrame, r: number, phase: number, t: number): void {
    orbOutline(this.#rad, r, t, f.lmh[0], f.lmh[1], f.lmh[2], f.level, phase);
    for (let i = 0; i < ORB_PTS; i++) {
      const a = (i / ORB_PTS) * TAU - Math.PI / 2;
      XS[i] = Math.cos(a) * this.#rad[i];
      YS[i] = Math.sin(a) * this.#rad[i];
    }
    ctx.beginPath();
    catmullRom(ctx, XS, YS, ORB_PTS, true);
    ctx.closePath();
  }
  draw(ctx: CanvasRenderingContext2D, f: VisFrame, env: VisEnv): void {
    const { w, h, dpr, pal } = env;
    const key = `${pal.base}|${pal.uniform}|${pal.light}`;
    if (key !== this.#key) {
      this.#key = key;
      const g = ctx.createRadialGradient(-0.35, -0.42, 0.05, 0, 0, 1.25);
      if (pal.light) {
        g.addColorStop(0, css(mix(pal.base, [255, 255, 255], 0.45)));
        g.addColorStop(0.55, css(pal.base));
        g.addColorStop(1, css(mix(pal.base, pal.text, 0.35)));
      } else {
        g.addColorStop(0, css(mix(pal.hi, [255, 255, 255], 0.4)));
        g.addColorStop(0.45, css(pal.base));
        g.addColorStop(1, css(pal.deep));
      }
      this.#body = g;
      this.#conic = pal.uniform ? null : bandConic(ctx, env);
      // Gloss over a multicolour body: light from the top left, shade at the far edge.
      const sh = ctx.createRadialGradient(-0.35, -0.42, 0.02, 0, 0, 1.2);
      sh.addColorStop(0, 'rgba(255,255,255,0.6)');
      sh.addColorStop(0.45, 'rgba(255,255,255,0)');
      sh.addColorStop(1, pal.light ? 'rgba(0,0,0,0.12)' : 'rgba(0,0,0,0.35)');
      this.#shine = sh;
    }
    const t = env.motion ? f.t : 0;
    if (env.motion) this.#spin += f.dt * 0.0004 * (0.4 + f.lmh[2] * 2);
    const m = Math.min(w, h);
    const R = m * 0.27;
    const bass = f.lmh[0];
    ctx.setTransform(dpr * R, 0, 0, dpr * R, dpr * (w / 2), dpr * (h / 2));

    // Halo.
    const hs = 2.3 + bass * 0.9 + f.beat * 0.3;
    ctx.globalAlpha = (0.3 + bass * 0.5 + f.beat * 0.15) * glowK(env);
    ctx.drawImage(glowSprite(pal.base, pal.light), -hs, -hs, hs * 2, hs * 2);
    ctx.globalAlpha = 1;

    // Shadow blob, out of phase: the metaball "second body".
    this.#blob(ctx, f, 1.1, 2.1, t * 0.8);
    additive(ctx, env);
    ctx.globalAlpha = pal.light ? 0.16 : 0.22;
    ctx.fillStyle = this.#conic ?? css(pal.base);
    ctx.fill();
    normal(ctx);

    // Main body.
    this.#blob(ctx, f, 1, 0, t);
    if (this.#conic) {
      ctx.fillStyle = this.#conic;
      ctx.fill();
      ctx.fillStyle = this.#shine!;
      ctx.fill();
    } else {
      ctx.fillStyle = this.#body!;
      ctx.fill();
    }
    ctx.strokeStyle = css(pal.hi, pal.light ? 0.5 : 0.65);
    ctx.lineWidth = 1.5 / R;
    ctx.stroke();

    // Inner core: a soft hot glow (no edge), brighter with the mids.
    if (!pal.light) {
      const cs = 1.1 + f.lmh[1] * 0.5 + bass * 0.2;
      ctx.globalCompositeOperation = 'lighter';
      ctx.globalAlpha = 0.35 + f.lmh[1] * 0.4;
      ctx.drawImage(glowSprite(pal.hi, false, true), -cs / 2 - 0.08, -cs / 2 - 0.1, cs, cs);
      normal(ctx);
    }

    // Orbiting droplets.
    const orbit = 1.42 + f.lmh[2] * 0.25 + bass * 0.2;
    ctx.fillStyle = css(pal.hi, pal.light ? 0.75 : 0.85);
    ctx.beginPath();
    for (let k = 0; k < 3; k++) {
      const a = this.#spin * (1 + k * 0.35) + (k * TAU) / 3;
      const r = (0.045 + f.lmh[2] * 0.06 + (k === 0 ? f.beat * 0.03 : 0)) * (1 + k * 0.2);
      const x = Math.cos(a) * orbit;
      const y = Math.sin(a) * orbit * 0.92;
      ctx.moveTo(x + r, y);
      ctx.arc(x, y, r, 0, TAU);
    }
    ctx.fill();
  }
}

// ── Particles ─────────────────────────────────────────────────────────────────

const MAX_PARTICLES = 300;

/**
 * Warp starfield plus beat bursts: stars stream out of the centre at a speed set by the music,
 * and every detected beat fires a burst of glowing sparks and an expanding shock ring. Total
 * particles (stars + sparks) never exceed 300; lower tiers halve that.
 */
class Particles implements Renderer {
  #pool = new ParticlePool(MAX_PARTICLES);
  #sx = new Float32Array(120);
  #sy = new Float32Array(120);
  #sz = new Float32Array(120);
  #rings = new Float32Array(8); // [age, strength] × 4
  #ringN = 0;
  #emit = 0;
  #seeded = false;
  layout(): void {}
  #star(i: number, far = true): void {
    const a = Math.random() * TAU;
    const r = 0.04 + Math.random() * 0.9;
    this.#sx[i] = Math.cos(a) * r;
    this.#sy[i] = Math.sin(a) * r;
    this.#sz[i] = far ? 0.7 + Math.random() * 0.3 : 0.08 + Math.random() * 0.92;
  }
  draw(ctx: CanvasRenderingContext2D, f: VisFrame, env: VisEnv): void {
    const { w, h, dpr, pal } = env;
    const budget = env.tier === 1 ? MAX_PARTICLES : MAX_PARTICLES / 2;
    const stars = env.tier === 1 ? 110 : env.tier === 2 ? 60 : 40;
    this.#pool.cap = budget - stars;
    if (!this.#seeded) {
      this.#seeded = true;
      for (let i = 0; i < this.#sx.length; i++) this.#star(i, false);
    }
    const cx = w / 2;
    const cy = h / 2;
    const m = Math.min(w, h);
    const reach = Math.hypot(w, h) * 0.5;
    const energy = (f.lmh[0] + f.lmh[1] + f.lmh[2]) / 3;
    const dt = env.motion ? f.dt : 0;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);

    // Centre glow.
    const cg = m * (0.5 + f.lmh[0] * 0.5 + f.beat * 0.3);
    ctx.globalAlpha = (0.18 + f.lmh[0] * 0.5 + f.beat * 0.3) * glowK(env);
    ctx.drawImage(glowSprite(pal.base, pal.light), cx - cg / 2, cy - cg / 2, cg, cg);
    ctx.globalAlpha = 1;

    // Stars: perspective streaks from the centre; speed follows the music.
    const speed = 0.00007 + energy * 0.0011 + f.beat * 0.0012;
    additive(ctx, env);
    for (let pass = 0; pass < 2; pass++) {
      ctx.beginPath();
      for (let i = 0; i < stars; i++) {
        let z = this.#sz[i];
        if (pass === 0) {
          z -= dt * speed;
          if (z <= 0.03) {
            this.#star(i);
            z = this.#sz[i];
          }
          this.#sz[i] = z;
        }
        const near = z < 0.45;
        if (near !== (pass === 1)) continue;
        const k = reach * 0.42;
        const x = cx + (this.#sx[i] / z) * k;
        const y = cy + (this.#sy[i] / z) * k;
        // Streak length grows with speed (warp), proportional to distance from the centre.
        const z0 = Math.min(1, z * (1.1 + speed * 700));
        const x0 = cx + (this.#sx[i] / z0) * k;
        const y0 = cy + (this.#sy[i] / z0) * k;
        ctx.moveTo(x0, y0);
        ctx.lineTo(x + 0.01, y);
      }
      ctx.lineCap = 'round';
      ctx.strokeStyle = css(pass === 0 ? pal.muted : pal.hi, pass === 0 ? 0.55 : 0.85);
      ctx.lineWidth = pass === 0 ? 1 : Math.max(1.4, m * 0.006);
      ctx.stroke();
    }

    // Beat: a burst of sparks and a shock ring.
    const pool = this.#pool;
    if (f.onset > 0 && env.motion) {
      const count = Math.round(10 + 36 * f.onset);
      for (let k = 0; k < count; k++) {
        const a = Math.random() * TAU;
        const sp = ((0.15 + Math.random() * 0.6) * (0.6 + f.onset) * m) / 1000;
        const r0 = m * (0.03 + Math.random() * 0.1);
        const tone = pal.uniform ? (Math.random() < 0.35 ? 1 : 0) : Math.floor(Math.random() * BANDS);
        if (!pool.spawn(cx + Math.cos(a) * r0, cy + Math.sin(a) * r0, Math.cos(a) * sp, Math.sin(a) * sp, 600 + Math.random() * 900, 0.6 + Math.random() * 1.2, tone)) break;
      }
      if (this.#ringN < 4) {
        this.#rings[this.#ringN * 2] = 0;
        this.#rings[this.#ringN * 2 + 1] = f.onset;
        this.#ringN++;
      }
    }
    // Between beats, the mids keep a gentle trickle of sparks coming.
    if (env.motion) {
      this.#emit += dt * (f.idle ? 0.004 : 0.004 + f.lmh[1] * 0.05);
      while (this.#emit >= 1) {
        this.#emit -= 1;
        const a = Math.random() * TAU;
        const sp = ((0.02 + Math.random() * 0.06) * m) / 1000;
        const tone = pal.uniform ? 0 : Math.floor(Math.random() * BANDS);
        pool.spawn(cx + Math.cos(a) * m * 0.05, cy + Math.sin(a) * m * 0.05, Math.cos(a) * sp, Math.sin(a) * sp, 1400 + Math.random() * 1200, 0.4 + Math.random() * 0.6, tone);
      }
    }
    pool.step(dt, 0.55);

    // Sparks: glow sprites fading out on dark cards; crisp ink dots shrinking away on light ones
    // (a soft glow on paper reads as a smudge).
    const unit = Math.max(7, m * 0.075);
    if (pal.light) {
      ctx.fillStyle = css(pal.base, 0.85);
      ctx.beginPath();
      for (let i = 0; i < pool.count; i++) {
        const life = pool.age[i] / pool.ttl[i];
        const r = unit * pool.size[i] * 0.09 * (1 - life);
        if (r < 0.3) continue;
        ctx.moveTo(pool.x[i] + r, pool.y[i]);
        ctx.arc(pool.x[i], pool.y[i], r, 0, TAU);
      }
      ctx.fill();
    } else {
      for (let i = 0; i < pool.count; i++) {
        const life = pool.age[i] / pool.ttl[i];
        const tone = pool.tone[i];
        const c = pal.uniform ? (tone === 1 ? pal.hi : pal.base) : pal.bands[tone];
        const s = unit * pool.size[i] * (1 - life * 0.4);
        ctx.globalAlpha = (1 - life) * (1 - life);
        ctx.drawImage(glowSprite(c, false, true), pool.x[i] - s / 2, pool.y[i] - s / 2, s, s);
      }
    }
    ctx.globalAlpha = 1;

    // Shock rings.
    let n = 0;
    for (let k = 0; k < this.#ringN; k++) {
      const age = this.#rings[k * 2] + dt;
      if (age > 700) continue;
      this.#rings[n * 2] = age;
      this.#rings[n * 2 + 1] = this.#rings[k * 2 + 1];
      const p = age / 700;
      ctx.strokeStyle = css(pal.hi, (1 - p) * 0.55 * this.#rings[n * 2 + 1]);
      ctx.lineWidth = 1 + (1 - p) * 3;
      ctx.beginPath();
      ctx.arc(cx, cy, m * (0.08 + p * 0.55), 0, TAU);
      ctx.stroke();
      n++;
    }
    this.#ringN = n;
    normal(ctx);
  }
}

// ── Terrain ───────────────────────────────────────────────────────────────────

const TER_MS = 85;
const TER_COLS = 29;

/**
 * Synthwave: a striped sun on a glowing horizon and a wireframe landscape built from recent
 * spectra, newest nearest, rolling away toward the horizon. A flat road down the middle,
 * mountains rising toward the sides (bass furthest out). Strips are drawn far to near, each
 * erasing what it hides, so mountains occlude the grid and the sun behind them.
 */
class Terrain implements Renderer {
  #hist = new RowHistory(22, TER_COLS);
  #acc = 0;
  #seed = 11;
  #line: CanvasGradient | string = '';
  #sun: CanvasGradient | null = null;
  #horizonGlow: CanvasGradient | null = null;
  #key = '';
  #pts = new Float32Array(TER_COLS * 2 * 23);
  layout(): void {
    this.#key = '';
  }
  #push(level: Float32Array): void {
    const row = this.#hist.push();
    const seed = (this.#seed = (this.#seed + 104729) | 0);
    for (let i = 0; i < TER_COLS; i++) {
      const x = (i / (TER_COLS - 1)) * 2 - 1;
      const u = Math.abs(x);
      const ramp = smooth(0.1, 0.62, u);
      const s = sampleAt(level, (1 - u) * 0.85);
      row[i] = ramp * (0.12 + s * 1.15) * (1 + u * u * 0.6) * (0.82 + 0.3 * Math.abs(hashNoise(seed + i))) + (1 - ramp) * 0.01 * hashNoise(seed * 5 + i);
    }
  }
  draw(ctx: CanvasRenderingContext2D, f: VisFrame, env: VisEnv): void {
    const { w, h, dpr, pal } = env;
    const rows = env.tier === 1 ? 22 : 16;
    if (this.#hist.count === 0) for (let i = 0; i < rows; i++) this.#push(f.level);
    const every = f.idle ? TER_MS * 2.2 : TER_MS;
    if (env.motion) this.#acc += f.dt;
    while (this.#acc >= every) {
      this.#acc -= every;
      this.#push(f.level);
    }
    const phase = env.motion ? this.#acc / every : 0;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    // Portrait cards: a lower horizon, so the sky isn't half the card.
    const horizon = h * (h > w * 1.1 ? 0.6 : 0.5);
    const cx = w / 2;
    const m = Math.min(w, h);
    const sunR = Math.min(w * 0.22, h * 0.34);
    const key = `${w}|${h}|${pal.base}|${pal.uniform}|${pal.light}`;
    if (key !== this.#key) {
      this.#key = key;
      this.#line = pal.uniform ? css(pal.base) : bandGradient(ctx, env, 0, 0, w, 0, true);
      const sg = ctx.createLinearGradient(0, horizon - sunR * 1.25, 0, horizon);
      sg.addColorStop(0, css(pal.light ? pal.base : mix(pal.hi, [255, 230, 160], 0.35)));
      sg.addColorStop(0.55, css(pal.base));
      sg.addColorStop(1, css(pal.light ? pal.deep : mix(pal.base, [255, 40, 140], 0.35)));
      this.#sun = sg;
      const hg = ctx.createLinearGradient(0, horizon - h * 0.16, 0, horizon + h * 0.04);
      hg.addColorStop(0, css(pal.base, 0));
      hg.addColorStop(0.8, css(pal.base, pal.light ? 0.16 : 0.32));
      hg.addColorStop(1, css(pal.hi, pal.light ? 0.1 : 0.2));
      this.#horizonGlow = hg;
    }
    const bass = f.lmh[0];

    // Sun: striped disc sitting on the horizon, breathing with the bass.
    const sr = sunR * (1 + bass * 0.06 + f.beat * 0.03);
    const sy = horizon - sr * 0.28;
    if (env.glow) {
      const gs = sr * 3.4;
      ctx.globalAlpha = (0.35 + bass * 0.35) * glowK(env);
      ctx.drawImage(glowSprite(pal.base, pal.light), cx - gs / 2, sy - gs / 2, gs, gs);
      ctx.globalAlpha = 1;
    }
    ctx.fillStyle = this.#sun!;
    ctx.beginPath();
    ctx.arc(cx, sy, sr, Math.PI, 0);
    ctx.lineTo(cx + sr, horizon);
    ctx.lineTo(cx - sr, horizon);
    ctx.closePath();
    ctx.fill();
    // Stripes cut out of the lower half, thicker toward the horizon, drifting down.
    ctx.fillStyle = '#000';
    ctx.globalCompositeOperation = 'destination-out';
    const drift = env.motion ? (f.t * 0.008) % 1 : 0;
    for (let k = 0; k < 6; k++) {
      const p = (k + drift) / 6;
      const y = sy - sr * 0.05 + p * (horizon - sy + sr * 0.05) + sr * 0.02;
      const th = 0.6 + p * sr * 0.07;
      ctx.fillRect(cx - sr - 2, y, sr * 2 + 4, th);
    }
    ctx.globalCompositeOperation = 'source-over';
    ctx.fillStyle = this.#horizonGlow!;
    ctx.fillRect(0, horizon - h * 0.16, w, h * 0.2);

    // Terrain: rows of world points, newest nearest.
    const cam: Camera = { cx, horizon, f: h * 0.62, height: 0.62 };
    const worldW = 3.4 * Math.max(1, w / h) * 0.6 + 1.4;
    const zNear = 0.55;
    const dz = 0.36;
    const zFar = zNear + rows * dz;
    const P = this.#pts;
    // Row r (0 = nearest, a virtual front row; 1..rows = history ages 0..rows-1).
    for (let r = 0; r <= rows; r++) {
      const age = r === 0 ? 0 : r - 1;
      const z = r === 0 ? zNear * 0.35 : zNear + (age + phase) * dz;
      const row = this.#hist.row(age);
      for (let i = 0; i < TER_COLS; i++) {
        const x = ((i / (TER_COLS - 1)) * 2 - 1) * worldW;
        project(cam, x, row[i] * 0.95, z, P2);
        P[(r * TER_COLS + i) * 2] = P2[0];
        P[(r * TER_COLS + i) * 2 + 1] = P2[1];
      }
    }
    ctx.lineJoin = 'round';
    const lwMax = Math.max(1.2, m * 0.006);
    for (let r = rows; r >= 1; r--) {
      const near = r - 1;
      const zf = zNear + (r - 1 + phase) * dz;
      const fog = 1 - Math.max(0, Math.min(1, (zf - zNear) / (zFar - zNear)));
      // Strip polygon: far row left → right, near row right → left.
      ctx.beginPath();
      for (let i = 0; i < TER_COLS; i++) {
        const o = (r * TER_COLS + i) * 2;
        if (i === 0) ctx.moveTo(P[o], P[o + 1]);
        else ctx.lineTo(P[o], P[o + 1]);
      }
      for (let i = TER_COLS - 1; i >= 0; i--) {
        const o = (near * TER_COLS + i) * 2;
        ctx.lineTo(P[o], P[o + 1] + (i === 0 || i === TER_COLS - 1 ? 1 : 0));
      }
      ctx.closePath();
      ctx.globalAlpha = 1;
      ctx.fillStyle = '#000';
      ctx.globalCompositeOperation = 'destination-out';
      ctx.fill();
      ctx.globalCompositeOperation = 'source-over';
      ctx.globalAlpha = pal.light ? 0.05 : 0.1 + 0.25 * fog;
      ctx.fillStyle = css(pal.light ? pal.base : pal.deep);
      ctx.fill();
      // Grid: the far row's line and the segments joining it to the near row.
      ctx.beginPath();
      for (let i = 0; i < TER_COLS; i++) {
        const o = (r * TER_COLS + i) * 2;
        if (i === 0) ctx.moveTo(P[o], P[o + 1]);
        else ctx.lineTo(P[o], P[o + 1]);
      }
      for (let i = 0; i < TER_COLS; i++) {
        const o = (r * TER_COLS + i) * 2;
        const q = (near * TER_COLS + i) * 2;
        ctx.moveTo(P[o], P[o + 1]);
        ctx.lineTo(P[q], P[q + 1]);
      }
      ctx.strokeStyle = this.#line;
      const a = Math.pow(fog, 0.8) * (r === rows ? 1 - phase : 1);
      if (env.glow && fog > 0.6) {
        additive(ctx, env);
        ctx.globalAlpha = a * 0.2 * glowK(env);
        ctx.lineWidth = lwMax * 3.2 * fog;
        ctx.stroke();
        ctx.globalCompositeOperation = 'source-over';
      }
      ctx.globalAlpha = Math.min(1, a * 1.1);
      ctx.lineWidth = 0.6 + (lwMax - 0.6) * fog;
      ctx.stroke();
      ctx.globalAlpha = 1;
    }
    normal(ctx);
  }
}

// ── Factory ───────────────────────────────────────────────────────────────────

export function createRenderer(style: VisStyleName): Renderer {
  switch (style) {
    case 'mirror': return new Mirror();
    case 'radial': return new Radial();
    case 'wave': return new Wave();
    case 'ring': return new Ring();
    case 'led': return new Led();
    case 'peaks': return new Peaks();
    case 'orb': return new Orb();
    case 'particles': return new Particles();
    case 'terrain': return new Terrain();
    default: return new Bars();
  }
}
