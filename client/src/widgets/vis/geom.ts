/**
 * Visualizer geometry (no DOM, runs in tests): smooth curves through points, the terrain's
 * perspective projection, a ring buffer of past spectra, a fixed-size particle pool and the
 * orb's outline. Path builders write into anything with the canvas path methods, so the
 * same code draws on a canvas and records in tests.
 */

export interface PathSink {
  moveTo(x: number, y: number): void;
  lineTo(x: number, y: number): void;
  bezierCurveTo(c1x: number, c1y: number, c2x: number, c2y: number, x: number, y: number): void;
}

/**
 * A Catmull-Rom spline through `n` points (as cubic Béziers), starting with `moveTo` unless
 * `join` (then `lineTo`, to continue a path). `closed` wraps around to the first point (the
 * caller closes the path). End tangents of an open curve use the end points themselves, so
 * the curve never overshoots past its ends.
 */
export function catmullRom(
  sink: PathSink,
  xs: ArrayLike<number>,
  ys: ArrayLike<number>,
  n: number,
  closed = false,
  join = false,
): void {
  if (n <= 0) return;
  if (join) sink.lineTo(xs[0], ys[0]);
  else sink.moveTo(xs[0], ys[0]);
  if (n === 1) return;
  const at = (i: number) => (closed ? ((i % n) + n) % n : Math.max(0, Math.min(n - 1, i)));
  const segs = closed ? n : n - 1;
  for (let i = 0; i < segs; i++) {
    const i0 = at(i - 1);
    const i1 = at(i);
    const i2 = at(i + 1);
    const i3 = at(i + 2);
    sink.bezierCurveTo(
      xs[i1] + (xs[i2] - xs[i0]) / 6,
      ys[i1] + (ys[i2] - ys[i0]) / 6,
      xs[i2] - (xs[i3] - xs[i1]) / 6,
      ys[i2] - (ys[i3] - ys[i1]) / 6,
      xs[i2],
      ys[i2],
    );
  }
}

/** A pinhole camera looking straight ahead (+z) from `height` above the ground. */
export interface Camera {
  /** Screen x of the vanishing point. */
  cx: number;
  /** Screen y of the horizon. */
  horizon: number;
  /** Focal length in pixels. */
  f: number;
  /** Eye height above the ground (world units). */
  height: number;
}

/**
 * Project the world point (x, y up, z ahead) to the screen, into `out[o]`, `out[o + 1]`.
 * Points at or behind the eye land on the near plane (z clamped to 0.01).
 */
export function project(cam: Camera, x: number, y: number, z: number, out: Float32Array, o = 0): void {
  const zz = Math.max(0.01, z);
  const k = cam.f / zz;
  out[o] = cam.cx + x * k;
  out[o + 1] = cam.horizon + (cam.height - y) * k;
}

/** Fixed ring of the last `cap` rows (each `width` floats). `row(0)` is the newest. */
export class RowHistory {
  readonly rows: Float32Array[];
  #head = -1;
  #count = 0;
  constructor(readonly cap: number, readonly width: number) {
    this.rows = Array.from({ length: cap }, () => new Float32Array(width));
  }
  get count(): number {
    return this.#count;
  }
  /** The slot the next row goes in: fill it, nothing is copied. */
  push(): Float32Array {
    this.#head = (this.#head + 1) % this.cap;
    this.#count = Math.min(this.cap, this.#count + 1);
    return this.rows[this.#head];
  }
  /** Row `age` steps old (0 = newest). Older than what's stored: the oldest. */
  row(age: number): Float32Array {
    const a = Math.min(Math.max(0, age), Math.max(0, this.#count - 1));
    return this.rows[(((this.#head - a) % this.cap) + this.cap) % this.cap];
  }
  clear(): void {
    this.#head = -1;
    this.#count = 0;
  }
}

/**
 * Particles in flat typed arrays (no objects, no garbage). Spawning past `cap` is refused, so
 * the count can never grow beyond it; dead particles are swapped out in `step`.
 */
export class ParticlePool {
  readonly x: Float32Array;
  readonly y: Float32Array;
  readonly vx: Float32Array;
  readonly vy: Float32Array;
  readonly age: Float32Array;
  readonly ttl: Float32Array;
  readonly size: Float32Array;
  /** Colour index (a band number). */
  readonly tone: Uint8Array;
  count = 0;
  constructor(readonly max: number) {
    this.x = new Float32Array(max);
    this.y = new Float32Array(max);
    this.vx = new Float32Array(max);
    this.vy = new Float32Array(max);
    this.age = new Float32Array(max);
    this.ttl = new Float32Array(max);
    this.size = new Float32Array(max);
    this.tone = new Uint8Array(max);
  }
  /** Current limit (≤ `max`); lowering it drops the oldest-indexed overflow at once. */
  cap = Infinity;
  get limit(): number {
    return Math.min(this.max, this.cap);
  }
  spawn(x: number, y: number, vx: number, vy: number, ttl: number, size: number, tone: number): boolean {
    if (this.count >= this.limit) return false;
    const i = this.count++;
    this.x[i] = x;
    this.y[i] = y;
    this.vx[i] = vx;
    this.vy[i] = vy;
    this.age[i] = 0;
    this.ttl[i] = ttl;
    this.size[i] = size;
    this.tone[i] = tone;
    return true;
  }
  /** Advance `dt` ms with velocity damping `drag` (per second); removes particles past their ttl. */
  step(dt: number, drag = 0.6): void {
    if (this.count > this.limit) this.count = this.limit;
    const damp = Math.exp((-drag * dt) / 1000);
    let i = 0;
    while (i < this.count) {
      this.age[i] += dt;
      if (this.age[i] >= this.ttl[i]) {
        this.#kill(i);
        continue;
      }
      this.vx[i] *= damp;
      this.vy[i] *= damp;
      this.x[i] += this.vx[i] * dt;
      this.y[i] += this.vy[i] * dt;
      i++;
    }
  }
  #kill(i: number): void {
    const j = --this.count;
    if (i === j) return;
    this.x[i] = this.x[j];
    this.y[i] = this.y[j];
    this.vx[i] = this.vx[j];
    this.vy[i] = this.vy[j];
    this.age[i] = this.age[j];
    this.ttl[i] = this.ttl[j];
    this.size[i] = this.size[j];
    this.tone[i] = this.tone[j];
  }
  clear(): void {
    this.count = 0;
  }
}

/**
 * The orb's outline: `n` radii around the circle for base radius `r`. Bass swells it, mids
 * add slow lobes, treble a finer shimmer, and the spectrum itself (mirrored around, heavily
 * blurred) pushes soft bumps out. Always positive and smooth.
 */
export function orbOutline(
  out: Float32Array,
  r: number,
  tMs: number,
  bass: number,
  mid: number,
  treble: number,
  spectrum: ArrayLike<number>,
  phase = 0,
): Float32Array {
  const n = out.length;
  const t = tMs / 1000;
  const nb = spectrum.length;
  for (let i = 0; i < n; i++) {
    const a = (i / n) * Math.PI * 2;
    // Spectrum around the circle: low bands at the top and bottom, mirrored left/right.
    const u = Math.abs(((i / n) * 2 + 0.5) % 2 - 1); // 0..1..0 around
    const p = u * (nb - 1);
    const j = Math.min(nb - 2, Math.floor(p));
    const s = spectrum[j] * (1 - (p - j)) + spectrum[j + 1] * (p - j);
    const lobes =
      Math.sin(a * 2 + t * 0.9 + phase) * (0.025 + mid * 0.09) +
      Math.sin(a * 3 - t * 1.3 + phase * 2) * (0.02 + mid * 0.06) +
      Math.sin(a * 5 + t * 2.1 - phase) * (0.008 + treble * 0.05) +
      Math.sin(a * 7 - t * 2.9) * treble * 0.025;
    out[i] = r * (1 + bass * 0.22 + lobes + s * 0.16);
  }
  // Two passes of a 3-tap blur around the ring: soft, never spiky.
  for (let pass = 0; pass < 2; pass++) {
    let prev = out[n - 1];
    const first = out[0];
    for (let i = 0; i < n; i++) {
      const cur = out[i];
      const next = i === n - 1 ? first : out[i + 1];
      out[i] = (prev + cur * 2 + next) / 4;
      prev = cur;
    }
  }
  return out;
}

/** Deterministic noise in -1..1 for an integer seed (hash, no state). */
export function hashNoise(seed: number): number {
  let h = (seed | 0) * 374761393;
  h = (h ^ (h >>> 13)) * 1274126177;
  h ^= h >>> 16;
  return ((h >>> 0) / 4294967295) * 2 - 1;
}
