/**
 * Visualizer signal shaping (no DOM, runs in tests): the shared attack/release smoothing every
 * style draws from, peak-hold with gravity, beat (onset) detection on the low bands, band
 * resampling, and the synthetic spectra used while the PC is silent (idle) and in previews.
 *
 * Everything works in place on preallocated arrays: nothing here allocates per frame.
 */

export const BANDS = 48;

/** Shared smoothing: rises fast (a kick lands at once), falls slowly (no flicker). */
export const ATTACK_MS = 28;
export const RELEASE_MS = 170;

/**
 * Ease `level` toward `target` with a fast attack and a slow release, frame-rate independent.
 * Returns the largest remaining distance (0 once settled).
 */
export function smoothInto(
  level: Float32Array,
  target: ArrayLike<number>,
  dt: number,
  attackMs = ATTACK_MS,
  releaseMs = RELEASE_MS,
): number {
  const up = 1 - Math.exp(-dt / attackMs);
  const down = 1 - Math.exp(-dt / releaseMs);
  let rest = 0;
  for (let i = 0; i < level.length; i++) {
    const d = target[i] - level[i];
    level[i] += d * (d > 0 ? up : down);
    const r = Math.abs(target[i] - level[i]);
    if (r > rest) rest = r;
  }
  return rest;
}

/** One smoothed value (bass energy, beat pulse): same attack/release rule as [smoothInto]. */
export function ease(v: number, target: number, dt: number, attackMs = ATTACK_MS, releaseMs = RELEASE_MS): number {
  const k = 1 - Math.exp(-dt / (target > v ? attackMs : releaseMs));
  return v + (target - v) * k;
}

/**
 * Peak-hold markers: each jumps up with its band, holds for `holdMs`, then falls under gravity
 * (slowly at first, faster the longer it falls), like a hardware spectrum analyser.
 */
export class PeakHold {
  readonly value: Float32Array;
  readonly #hold: Float32Array;
  readonly #vel: Float32Array;
  constructor(n: number, readonly holdMs = 420, readonly gravity = 2.6e-6) {
    this.value = new Float32Array(n);
    this.#hold = new Float32Array(n);
    this.#vel = new Float32Array(n);
  }
  update(levels: ArrayLike<number>, dt: number): void {
    for (let i = 0; i < this.value.length; i++) {
      const l = levels[i];
      if (l >= this.value[i]) {
        this.value[i] = l;
        this.#hold[i] = this.holdMs;
        this.#vel[i] = 0;
      } else if (this.#hold[i] > 0) {
        this.#hold[i] -= dt;
      } else {
        this.#vel[i] += this.gravity * dt;
        this.value[i] = Math.max(l, this.value[i] - this.#vel[i] * dt);
      }
    }
  }
  reset(): void {
    this.value.fill(0);
    this.#hold.fill(0);
    this.#vel.fill(0);
  }
}

/** Mean of `src[from..to)`. */
export function meanOf(src: ArrayLike<number>, from: number, to: number): number {
  let s = 0;
  for (let i = from; i < to; i++) s += src[i];
  return to > from ? s / (to - from) : 0;
}

/** Low / mid / high energy of a 48-band frame (bands: 30 Hz–16 kHz, log spaced). */
export function split3(levels: ArrayLike<number>, out: Float32Array): Float32Array {
  out[0] = meanOf(levels, 0, 8); // ~30–150 Hz: kick and bass
  out[1] = meanOf(levels, 8, 28); // ~150 Hz–2 kHz
  out[2] = meanOf(levels, 28, levels.length);
  return out;
}

/**
 * Onset detector on the low bands: a beat is energy clearly above its own recent average
 * (moving average + a margin that grows with the variance), while rising, at most once per
 * `cooldownMs`. `update` returns the beat strength (0 = no beat this frame, else 0..1).
 */
export class BeatDetector {
  avg = 0;
  dev = 0;
  #prev = 0;
  #cool = 0;
  constructor(
    readonly windowMs = 900,
    readonly cooldownMs = 190,
    /** Below this energy nothing counts (silence, room noise). */
    readonly floor = 0.12,
  ) {}
  update(energy: number, dt: number): number {
    const k = 1 - Math.exp(-dt / this.windowMs);
    const rising = energy - this.#prev;
    this.#prev = energy;
    this.#cool -= dt;
    const over = energy - this.avg;
    const threshold = this.avg * 0.18 + this.dev * 0.7 + 0.04;
    let hit = 0;
    if (this.#cool <= 0 && energy > this.floor && over > threshold && rising > 0) {
      hit = Math.min(1, 0.35 + over * 2.2);
      this.#cool = this.cooldownMs;
    }
    this.avg += (energy - this.avg) * k;
    this.dev += (Math.abs(over) - this.dev) * k;
    return hit;
  }
  reset(): void {
    this.avg = this.dev = this.#prev = this.#cool = 0;
  }
}

/** Resample `src` to `out.length` values (area average when shrinking, linear when growing). */
export function resample(src: ArrayLike<number>, out: Float32Array): Float32Array {
  const n = src.length;
  const m = out.length;
  if (m === n) {
    for (let i = 0; i < n; i++) out[i] = src[i];
    return out;
  }
  if (m < n) {
    const k = n / m;
    for (let i = 0; i < m; i++) {
      const a = i * k;
      const b = a + k;
      let s = 0;
      for (let j = Math.floor(a); j < Math.ceil(b); j++) {
        const w = Math.min(b, j + 1) - Math.max(a, j);
        s += src[j] * w;
      }
      out[i] = s / k;
    }
    return out;
  }
  for (let i = 0; i < m; i++) {
    const x = (i / (m - 1)) * (n - 1);
    const j = Math.min(n - 2, Math.floor(x));
    const f = x - j;
    out[i] = src[j] * (1 - f) + src[j + 1] * f;
  }
  return out;
}

/** Spectrum value at a fractional band position `x` in 0..1 (linear interpolation). */
export function sampleAt(src: ArrayLike<number>, x: number): number {
  const p = Math.max(0, Math.min(1, x)) * (src.length - 1);
  const j = Math.min(src.length - 2, Math.floor(p));
  const f = p - j;
  return src[j] * (1 - f) + src[j + 1] * f;
}

/**
 * The calm spectrum drawn while the PC is silent: a low, slowly breathing slope with a ripple
 * travelling across it. Never zero (so every style still has a shape), never loud.
 */
export function idleBands(tMs: number, out: Float32Array): Float32Array {
  const t = tMs / 1000;
  const breathe = 0.5 + 0.5 * Math.sin(t * 0.9);
  for (let i = 0; i < out.length; i++) {
    const x = i / (out.length - 1);
    const slope = 0.1 * Math.exp(-x * 2.4);
    const ripple = 0.035 * (1 + Math.sin(t * 1.3 - x * 9)) + 0.02 * (1 + Math.sin(t * 0.7 + x * 15));
    out[i] = 0.025 + slope * (0.6 + 0.4 * breathe) + ripple;
  }
  return out;
}

/**
 * A believable song for previews: a kick on every beat at `bpm`, a snare on the backbeat,
 * hi-hats on the off-beats, a bass line and a slowly moving mid-range "melody".
 */
export function synthBands(tMs: number, out: Float32Array, bpm = 124): Float32Array {
  const t = tMs / 1000;
  const beat = (t * bpm) / 60;
  const ph = beat % 1;
  const kick = Math.exp(-ph * 7);
  const bar = Math.floor(beat) % 4;
  const snare = bar % 2 === 1 ? Math.exp(-ph * 9) : 0;
  const hat = Math.exp(-((beat + 0.5) % 1) * 14);
  const n = out.length;
  for (let i = 0; i < n; i++) {
    const x = i / (n - 1);
    const low = Math.exp(-x * 9) * (0.22 + 0.55 * kick);
    const bass = Math.exp(-((x - 0.14) ** 2) / 0.004) * (0.32 + 0.18 * Math.sin(t * 2.3));
    const melody = Math.exp(-((x - 0.42 - 0.08 * Math.sin(t * 0.8)) ** 2) / 0.012) * (0.35 + 0.2 * Math.sin(t * 3.1 + i));
    const body = 0.24 + 0.12 * Math.exp(-x * 1.6) - 0.1 * x + 0.06 * Math.sin(t * 2.1 + i * 0.45);
    const sn = snare * 0.4 * Math.exp(-((x - 0.55) ** 2) / 0.05);
    const hh = hat * 0.3 * Math.max(0, x - 0.6) * 2.4;
    out[i] = Math.max(0.02, Math.min(1, low + bass + melody + body + sn + hh));
  }
  return out;
}

/** Whether a frame is (near) silence. */
export function isQuiet(levels: ArrayLike<number>, eps = 0.012): boolean {
  for (let i = 0; i < levels.length; i++) if (levels[i] > eps) return false;
  return true;
}
