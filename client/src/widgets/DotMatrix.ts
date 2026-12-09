/**
 * Dot-matrix display (spec §14): a 5×7 LED font, frames (how bright each dot should be), an
 * engine that eases dots between frames dot by dot and paints only when something changed, and
 * the canvas that draws them as a full field of faint dots with the lit ones glowing.
 *
 * Everything above `DotCanvas` is pure (no DOM) so it runs in tests.
 */

// ── Fonts ────────────────────────────────────────────────────────────────────

export interface Glyph {
  /** Width in dots. */
  w: number;
  /** One bit mask per row, top first; bit `w - 1` is the leftmost dot. */
  rows: number[];
}
export interface Font {
  h: number;
  glyphs: Record<string, Glyph>;
}

const g5 = (...rows: number[]): Glyph => ({ w: 5, rows });

/** 5×7 LED font: rounded, even-stroke digits, A–Z, colon and a few marks. */
export const FONT: Font = {
  h: 7,
  glyphs: {
    '0': g5(0x0e, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0e),
    '1': g5(0x04, 0x0c, 0x04, 0x04, 0x04, 0x04, 0x0e),
    '2': g5(0x0e, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1f),
    '3': g5(0x0e, 0x11, 0x01, 0x06, 0x01, 0x11, 0x0e),
    '4': g5(0x02, 0x06, 0x0a, 0x12, 0x1f, 0x02, 0x02),
    '5': g5(0x1f, 0x10, 0x1e, 0x01, 0x01, 0x11, 0x0e),
    '6': g5(0x0e, 0x10, 0x10, 0x1e, 0x11, 0x11, 0x0e),
    '7': g5(0x1f, 0x01, 0x02, 0x04, 0x04, 0x04, 0x04),
    '8': g5(0x0e, 0x11, 0x11, 0x0e, 0x11, 0x11, 0x0e),
    '9': g5(0x0e, 0x11, 0x11, 0x0f, 0x01, 0x01, 0x0e),
    A: g5(0x0e, 0x11, 0x11, 0x1f, 0x11, 0x11, 0x11),
    B: g5(0x1e, 0x11, 0x11, 0x1e, 0x11, 0x11, 0x1e),
    C: g5(0x0e, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0e),
    D: g5(0x1c, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1c),
    E: g5(0x1f, 0x10, 0x10, 0x1e, 0x10, 0x10, 0x1f),
    F: g5(0x1f, 0x10, 0x10, 0x1e, 0x10, 0x10, 0x10),
    G: g5(0x0e, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0f),
    H: g5(0x11, 0x11, 0x11, 0x1f, 0x11, 0x11, 0x11),
    I: g5(0x0e, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0e),
    J: g5(0x07, 0x02, 0x02, 0x02, 0x02, 0x12, 0x0c),
    K: g5(0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11),
    L: g5(0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1f),
    M: g5(0x11, 0x1b, 0x15, 0x15, 0x11, 0x11, 0x11),
    N: g5(0x11, 0x11, 0x19, 0x15, 0x13, 0x11, 0x11),
    O: g5(0x0e, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0e),
    P: g5(0x1e, 0x11, 0x11, 0x1e, 0x10, 0x10, 0x10),
    Q: g5(0x0e, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0d),
    R: g5(0x1e, 0x11, 0x11, 0x1e, 0x14, 0x12, 0x11),
    S: g5(0x0f, 0x10, 0x10, 0x0e, 0x01, 0x01, 0x1e),
    T: g5(0x1f, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04),
    U: g5(0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0e),
    V: g5(0x11, 0x11, 0x11, 0x11, 0x11, 0x0a, 0x04),
    W: g5(0x11, 0x11, 0x11, 0x15, 0x15, 0x15, 0x0a),
    X: g5(0x11, 0x11, 0x0a, 0x04, 0x0a, 0x11, 0x11),
    Y: g5(0x11, 0x11, 0x11, 0x0a, 0x04, 0x04, 0x04),
    Z: g5(0x1f, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1f),
    ':': { w: 1, rows: [0, 0, 1, 0, 1, 0, 0] },
    '.': { w: 1, rows: [0, 0, 0, 0, 0, 0, 1] },
    '-': g5(0, 0, 0, 0x1f, 0, 0, 0),
    '/': g5(0x01, 0x01, 0x02, 0x04, 0x08, 0x10, 0x10),
    ' ': g5(0, 0, 0, 0, 0, 0, 0),
  },
};

const g4 = (...rows: number[]): Glyph => ({ w: 4, rows });

/**
 * 5-row font for small marks beside the big digits (AM/PM). A and P are 4 wide so their bowls
 * read at small pitch; M is 5 wide so its middle stroke shows (a 3-wide M reads as H).
 */
export const MINI: Font = {
  h: 5,
  glyphs: {
    A: g4(0b0110, 0b1001, 0b1111, 0b1001, 0b1001),
    P: g4(0b1110, 0b1001, 0b1110, 0b1000, 0b1000),
    M: { w: 5, rows: [0b10001, 0b11011, 0b10101, 0b10001, 0b10001] },
    ' ': g4(0, 0, 0, 0, 0),
  },
};

/** A character's glyph: lower case as upper case, anything unknown as a blank. */
function glyphOf(ch: string, font: Font): Glyph {
  return font.glyphs[ch] ?? font.glyphs[ch.toUpperCase()] ?? font.glyphs[' '] ?? { w: 0, rows: [] };
}

/** Width in dots of `text` set in `font`, one blank column between characters. */
export function textWidth(text: string, font: Font): number {
  const chars = [...text];
  return chars.reduce((w, ch) => w + glyphOf(ch, font).w, 0) + Math.max(0, chars.length - 1);
}

// ── Frames ───────────────────────────────────────────────────────────────────

/** What the display should show: a brightness (0..1) per dot, row by row. */
export interface Frame {
  cols: number;
  rows: number;
  level: Float32Array;
  /**
   * When each dot moves in a change, 0 (first) .. 1 (last): the dot-by-dot sweep. Glyph dots go
   * top to bottom, left to right within their character.
   */
  order: Float32Array;
}

export class FrameBuilder {
  readonly cols: number;
  readonly rows: number;
  readonly #level: Float32Array;
  readonly #order: Float32Array;

  constructor(cols: number, rows: number) {
    this.cols = Math.max(0, Math.floor(cols));
    this.rows = Math.max(0, Math.floor(rows));
    this.#level = new Float32Array(this.cols * this.rows);
    this.#order = new Float32Array(this.cols * this.rows);
  }

  /** Light one dot (dots outside the frame are dropped). */
  dot(x: number, y: number, level: number, order = 0): void {
    if (x < 0 || y < 0 || x >= this.cols || y >= this.rows) return;
    this.#level[y * this.cols + x] = Math.min(1, Math.max(0, level));
    this.#order[y * this.cols + x] = order;
  }

  /** Set `text` with its top-left at (x, y); returns its width. */
  text(x: number, y: number, text: string, font: Font, level = 1): number {
    let cx = x;
    for (const ch of text) {
      const g = glyphOf(ch, font);
      const span = Math.max(1, font.h - 1 + (g.w - 1) * 0.35);
      for (let r = 0; r < font.h; r++) {
        const bits = g.rows[r] ?? 0;
        for (let c = 0; c < g.w; c++) {
          if (bits & (1 << (g.w - 1 - c))) this.dot(cx + c, y + r, level, (r + c * 0.35) / span);
        }
      }
      cx += g.w + 1;
    }
    return Math.max(0, cx - x - 1);
  }

  /**
   * A row of `len` dots: the whole track faintly at `track`, the first `lit` of them on at
   * `level`, so a single lit dot still reads as the start of a bar.
   */
  bar(x: number, y: number, len: number, lit: number, level: number, track: number): void {
    const n = Math.min(len, Math.max(0, Math.floor(lit)));
    for (let i = 0; i < len; i++) this.dot(x + i, y, i < n ? level : track);
  }

  build(): Frame {
    return { cols: this.cols, rows: this.rows, level: this.#level.slice(), order: this.#order.slice() };
  }
}

/** `text` alone, in a frame exactly its size. */
export function frameText(text: string, font: Font, level = 1): Frame {
  const b = new FrameBuilder(textWidth(text, font), font.h);
  b.text(0, 0, text, font, level);
  return b.build();
}

/** Brightness of lit bar dots next to the digits. */
export const BAR_LEVEL = 0.5;
/** Brightness of the bar's track: above the unlit field, well below the lit dots. */
export const BAR_TRACK = 0.26;
/** Blank rows between stacked lines, and above a bar. */
const LINE_GAP = 2;

type Shape = 'row' | 'stack';
const pad2 = (n: number) => String(n).padStart(2, '0');

/** Lines of big text, then optional small text beside the first line and an optional bar. */
function compose(o: {
  lines: string[];
  shape: Shape;
  mini?: string | null;
  bar?: number | null;
  level: number;
}): Frame {
  const lines = o.shape === 'row' ? [o.lines.join(':')] : o.lines;
  const textW = Math.max(...lines.map((l) => textWidth(l, FONT)));
  const miniW = o.mini ? textWidth(o.mini, MINI) : 0;
  const stacked = o.shape === 'stack' && o.mini;
  const cols = Math.max(textW + (o.mini && !stacked ? 1 + miniW : 0), stacked ? miniW : 0);
  let rows = lines.length * FONT.h + (lines.length - 1) * LINE_GAP;
  const miniY = stacked ? rows + LINE_GAP : FONT.h - MINI.h;
  if (stacked) rows = miniY + MINI.h;
  const barY = rows + 1;
  if (o.bar != null) rows = barY + 1;

  const b = new FrameBuilder(cols, rows);
  lines.forEach((l, i) => b.text(Math.floor((textW - textWidth(l, FONT)) / 2), i * (FONT.h + LINE_GAP), l, FONT, o.level));
  if (o.mini) b.text(stacked ? Math.floor((cols - miniW) / 2) : textW + 1, miniY, o.mini, MINI, o.level * 0.75);
  if (o.bar != null) b.bar(0, barY, textW, o.bar * textW, BAR_LEVEL * o.level, BAR_TRACK * o.level);
  return b.build();
}

export interface ClockTime { h: number; m: number; s: number }

/**
 * The clock: `HH:MM` (or `HH:MM:SS`) in a row, or hours over minutes (over seconds) stacked.
 * Without seconds digits a thin bar under the time fills over the minute. 12-hour time drops the
 * leading zero and puts AM/PM in small dots beside (or under) the time.
 */
export function clockFrame(t: ClockTime, o: { seconds: boolean; h24: boolean; shape: Shape; level?: number }): Frame {
  // In a row a blank keeps the width steady from 9:59 to 10:00; stacked, the bare hour centres.
  const h12 = String(t.h % 12 || 12);
  const h = o.h24 ? pad2(t.h) : o.shape === 'row' ? h12.padStart(2, ' ') : h12;
  const lines = [h, pad2(t.m), ...(o.seconds ? [pad2(t.s)] : [])];
  return compose({
    lines,
    shape: o.shape,
    mini: o.h24 ? null : t.h < 12 ? 'AM' : 'PM',
    bar: o.seconds ? null : Math.floor(((t.s % 60) + 1) / 60 * 1000) / 1000,
    level: o.level ?? 1,
  });
}

export interface TimerReading {
  mode: 'countdown' | 'stopwatch';
  remaining_s: number;
  total_s: number;
  running: boolean;
  elapsed_s: number;
}

/**
 * The timer: `MM:SS` (`H:MM:SS` from an hour, or for a countdown of an hour or more, so the width
 * holds while it runs) with a bar under it: the time left of a countdown, the seconds of a
 * stopwatch. `level` dims the whole readout (the finish flash).
 */
export function timerFrame(t: TimerReading, o: { shape: Shape; level?: number }): Frame {
  const countdown = t.mode === 'countdown';
  const v = Math.max(0, Math.floor(countdown ? t.remaining_s : t.elapsed_s));
  const hours = v >= 3600 || (countdown && t.total_s >= 3600);
  const mm = pad2(Math.floor(v / 60) % (hours ? 60 : 100));
  const ss = pad2(v % 60);
  const lines = hours ? (o.shape === 'row' ? [String(Math.floor(v / 3600)), mm, ss] : [`${Math.floor(v / 3600)}:${mm}`, ss]) : [mm, ss];
  const bar = countdown ? (t.total_s > 0 ? Math.ceil((v / t.total_s) * 1000) / 1000 : 0) : ((v % 60) + 1) / 60;
  return compose({ lines, shape: o.shape, bar, level: o.level ?? 1 });
}

/** Dot pitch (px) that fits `cols × rows` dots, plus a dot of margin all round, in `w × h`. */
export function fitPitch(cols: number, rows: number, w: number, h: number): number {
  return Math.max(0, Math.min(w / (cols + 2), h / (rows + 2)));
}

/** The frame that gets the biggest dots in a `w × h` box (the first on a tie). */
export function pickFrame(frames: readonly Frame[], w: number, h: number): Frame {
  let best = frames[0];
  for (const f of frames) if (fitPitch(f.cols, f.rows, w, h) > fitPitch(best.cols, best.rows, w, h) + 1e-6) best = f;
  return best;
}

// ── Engine: eases dots between frames ────────────────────────────────────────

/** A change takes at most this long, sweep included. */
export const TRANSITION_MS = 250;
/** Each dot's own fade. */
const FADE_MS = 150;
/** Spread of fade starts across a glyph (dot by dot). */
const SWEEP_MS = TRANSITION_MS - FADE_MS;

const easeOut = (p: number) => 1 - (1 - p) ** 3;

export interface EngineOptions {
  /** Draw these levels (row by row, `cols × rows`). Called only when something changed. */
  paint: (levels: Float32Array, cols: number, rows: number) => void;
  /** Run `cb` before the next frame (requestAnimationFrame). */
  schedule: (cb: () => void) => void;
  now: () => number;
  /** False: changes jump (reduced motion). */
  animate?: () => boolean;
}

/**
 * Holds what is on the display. A new frame of the same size fades the dots that differ (each
 * starting a little later along the sweep), scheduling frames only until they land; an equal
 * frame does nothing. A frame of another size (a layout switch) is drawn at once.
 */
export class DotEngine {
  readonly #o: EngineOptions;
  #cols = 0;
  #rows = 0;
  #cur: Float32Array | null = null;
  #from = new Float32Array(0);
  #to = new Float32Array(0);
  /** Fade start per dot; NaN when the dot is still. */
  #start = new Float64Array(0);
  #scheduled = false;

  constructor(o: EngineOptions) {
    this.#o = o;
  }

  set(f: Frame): void {
    const n = f.cols * f.rows;
    if (!this.#cur || f.cols !== this.#cols || f.rows !== this.#rows) {
      this.#cols = f.cols;
      this.#rows = f.rows;
      this.#cur = f.level.slice();
      this.#from = f.level.slice();
      this.#to = f.level.slice();
      this.#start = new Float64Array(n).fill(NaN);
      this.repaint();
      return;
    }
    const animate = this.#o.animate?.() ?? true;
    const now = this.#o.now();
    let changed = false;
    for (let i = 0; i < n; i++) {
      if (f.level[i] === this.#to[i]) continue;
      changed = true;
      this.#to[i] = f.level[i];
      if (animate) {
        this.#from[i] = this.#cur[i];
        this.#start[i] = now + f.order[i] * SWEEP_MS;
      } else {
        this.#cur[i] = f.level[i];
        this.#start[i] = NaN;
      }
    }
    if (!changed) return;
    if (animate) this.#kick();
    else this.repaint();
  }

  /** Draw what is shown now again (new size or colours). */
  repaint(): void {
    if (this.#cur) this.#o.paint(this.#cur, this.#cols, this.#rows);
  }

  #kick() {
    if (this.#scheduled) return;
    this.#scheduled = true;
    this.#o.schedule(this.#step);
  }

  #step = () => {
    this.#scheduled = false;
    const cur = this.#cur;
    if (!cur) return;
    const now = this.#o.now();
    let busy = false;
    for (let i = 0; i < cur.length; i++) {
      const s = this.#start[i];
      if (Number.isNaN(s)) continue;
      const p = (now - s) / FADE_MS;
      if (p >= 1) {
        cur[i] = this.#to[i];
        this.#start[i] = NaN;
      } else {
        if (p > 0) cur[i] = this.#from[i] + (this.#to[i] - this.#from[i]) * easeOut(p);
        busy = true;
      }
    }
    this.#o.paint(cur, this.#cols, this.#rows);
    if (busy) this.#kick();
  };
}

// ── Canvas ───────────────────────────────────────────────────────────────────

export interface DotStyle {
  /** Lit dot colour. */
  lit: string;
  /** Halo colour round lit dots; null = no glow (lower quality tiers). */
  glow: string | null;
  /** Unlit dot colour. */
  unlit: string;
  /** Light theme: softer halo, no highlight. */
  light: boolean;
}

/** Dot diameter as a share of the pitch. */
const DOT = 0.74;

/**
 * Draws frames as a field of dots filling the whole canvas: the frame's dots sit centred in it,
 * every other position is an unlit dot. The pitch is a whole number of device pixels so dots stay
 * crisp; the unlit field and the lit dot (with its halo) are pre-rendered once per size/style.
 */
export class DotCanvas {
  readonly #canvas: HTMLCanvasElement;
  readonly #ctx: CanvasRenderingContext2D | null;
  #style: DotStyle = { lit: '#fff', glow: null, unlit: 'rgba(255,255,255,0.08)', light: false };
  #geo: { key: string; pitch: number; ox: number; oy: number; cx: number; cy: number; gc: number; gr: number } | null = null;
  #field: HTMLCanvasElement | null = null;
  #sprite: HTMLCanvasElement | null = null;

  constructor(canvas: HTMLCanvasElement) {
    this.#canvas = canvas;
    this.#ctx = canvas.getContext('2d');
  }

  /** CSS size and pixel ratio of the canvas. */
  size(cssW: number, cssH: number, dpr: number): void {
    const w = Math.max(1, Math.round(cssW * dpr));
    const h = Math.max(1, Math.round(cssH * dpr));
    if (w === this.#canvas.width && h === this.#canvas.height) return;
    this.#canvas.width = w;
    this.#canvas.height = h;
    this.#geo = null;
  }

  /** New colours / glow; returns whether anything changed. */
  style(s: DotStyle): boolean {
    const o = this.#style;
    if (o.lit === s.lit && o.glow === s.glow && o.unlit === s.unlit && o.light === s.light) return false;
    this.#style = s;
    this.#geo = null;
    return true;
  }

  draw(levels: Float32Array, cols: number, rows: number): void {
    const ctx = this.#ctx;
    if (!ctx) return;
    const g = this.#layout(cols, rows);
    const { width: W, height: H } = this.#canvas;
    ctx.clearRect(0, 0, W, H);
    if (!g) return;
    if (this.#field) ctx.drawImage(this.#field, 0, 0);
    const sprite = this.#sprite;
    if (!sprite) return;
    const p = g.pitch;
    // Dark themes: light adds up (bloom brightens what's behind it, never veils it).
    if (!this.#style.light) ctx.globalCompositeOperation = 'lighter';
    for (let y = 0; y < rows; y++) {
      for (let x = 0; x < cols; x++) {
        const v = levels[y * cols + x];
        if (v < 0.004) continue;
        ctx.globalAlpha = v;
        ctx.drawImage(sprite, g.ox + (g.cx + x) * p - p, g.oy + (g.cy + y) * p - p);
      }
    }
    ctx.globalAlpha = 1;
    ctx.globalCompositeOperation = 'source-over';
  }

  #layout(cols: number, rows: number) {
    const { width: W, height: H } = this.#canvas;
    const key = `${W}x${H}/${cols}x${rows}`;
    if (this.#geo?.key === key) return this.#geo;
    const pitch = Math.floor(fitPitch(cols, rows, W, H));
    if (pitch < 2 || cols === 0 || rows === 0) {
      this.#geo = null;
      return null;
    }
    // Whole field; same parity as the frame so the frame sits exactly in the middle.
    let gc = Math.floor(W / pitch);
    let gr = Math.floor(H / pitch);
    if ((gc - cols) % 2) gc--;
    if ((gr - rows) % 2) gr--;
    const geo = {
      key,
      pitch,
      gc,
      gr,
      ox: Math.round((W - gc * pitch) / 2),
      oy: Math.round((H - gr * pitch) / 2),
      cx: (gc - cols) / 2,
      cy: (gr - rows) / 2,
    };
    this.#geo = geo;
    this.#field = this.#bakeField(geo);
    this.#sprite = this.#bakeSprite(pitch);
    return geo;
  }

  #bakeField(g: { pitch: number; ox: number; oy: number; gc: number; gr: number }): HTMLCanvasElement | null {
    const c = document.createElement('canvas');
    c.width = this.#canvas.width;
    c.height = this.#canvas.height;
    const ctx = c.getContext('2d');
    if (!ctx) return null;
    const r = (g.pitch * DOT) / 2;
    ctx.fillStyle = this.#style.unlit;
    ctx.beginPath();
    for (let y = 0; y < g.gr; y++) {
      for (let x = 0; x < g.gc; x++) {
        const cx = g.ox + (x + 0.5) * g.pitch;
        const cy = g.oy + (y + 0.5) * g.pitch;
        ctx.moveTo(cx + r, cy);
        ctx.arc(cx, cy, r, 0, Math.PI * 2);
      }
    }
    ctx.fill();
    return c;
  }

  /** One lit dot centred in a 3×3-pitch square: halo, body, and a small highlight. */
  #bakeSprite(pitch: number): HTMLCanvasElement | null {
    const s = this.#style;
    const c = document.createElement('canvas');
    c.width = c.height = pitch * 3;
    const ctx = c.getContext('2d');
    if (!ctx) return null;
    const m = pitch * 1.5;
    const r = (pitch * DOT) / 2;
    if (s.glow) {
      // Bloom: bright at the dot's rim, gone before the next dot, so unlit neighbours stay crisp.
      const halo = ctx.createRadialGradient(m, m, r * 0.9, m, m, pitch * 1.15);
      halo.addColorStop(0, withAlpha(s.glow, 0.85));
      halo.addColorStop(0.35, withAlpha(s.glow, 0.22));
      halo.addColorStop(1, withAlpha(s.glow, 0));
      ctx.globalAlpha = s.light ? 0.45 : 1;
      ctx.fillStyle = halo;
      ctx.fillRect(0, 0, c.width, c.height);
      ctx.globalAlpha = 1;
    }
    ctx.fillStyle = s.lit;
    ctx.beginPath();
    ctx.arc(m, m, r, 0, Math.PI * 2);
    ctx.fill();
    if (!s.light && r >= 2.5) {
      // A hot centre, like the die inside an LED lens.
      const hot = ctx.createRadialGradient(m, m, 0, m, m, r);
      hot.addColorStop(0, 'rgba(255,255,255,0.5)');
      hot.addColorStop(0.45, 'rgba(255,255,255,0.14)');
      hot.addColorStop(1, 'rgba(255,255,255,0)');
      ctx.fillStyle = hot;
      ctx.beginPath();
      ctx.arc(m, m, r, 0, Math.PI * 2);
      ctx.fill();
    }
    return c;
  }
}

// ── Mounting: canvas + engine + theme, quality tier, size and visibility ─────

/** `rgba(r,g,b,a)` (as `plainColor` makes) with its alpha scaled by `k`. */
function withAlpha(rgba: string, k: number): string {
  const m = /^rgba\((\d+),(\d+),(\d+),([\d.]+)\)$/.exec(rgba);
  return m ? `rgba(${m[1]},${m[2]},${m[3]},${(Number(m[4]) * k).toFixed(3)})` : rgba;
}

let colorProbe: CanvasRenderingContext2D | null | undefined;

/**
 * Any CSS colour the page computed (`oklab(…)`, `color(srgb …)` from `color-mix`) as plain
 * `rgba()`, by painting one pixel. Falls back to the string itself.
 */
export function plainColor(css: string): string {
  if (colorProbe === undefined) {
    const c = document.createElement('canvas');
    c.width = c.height = 1;
    colorProbe = c.getContext('2d', { willReadFrequently: true });
  }
  const ctx = colorProbe;
  if (!ctx) return css;
  ctx.clearRect(0, 0, 1, 1);
  ctx.fillStyle = 'rgba(0,0,0,0)'; // a colour the canvas can't parse leaves this, not the last one
  ctx.fillStyle = css;
  ctx.fillRect(0, 0, 1, 1);
  const [r, g, b, a] = ctx.getImageData(0, 0, 1, 1).data;
  return `rgba(${r},${g},${b},${(a / 255).toFixed(3)})`;
}

/**
 * Dot colours as CSS, computed where the display sits (so a card's own accent applies). A parent
 * can set `--dot-lit` / `--dot-glow` / `--dot-off` to override them. `light`: a light theme.
 */
function dotColors(light: boolean) {
  return {
    lit: `var(--dot-lit, color-mix(in oklab, var(--accent) ${light ? '86%, black' : '80%, white'}))`,
    glow: `var(--dot-glow, color-mix(in oklab, var(--accent) ${light ? '45%' : '75%'}, transparent))`,
    unlit: 'var(--dot-off, color-mix(in oklab, var(--text) 8%, transparent))',
  };
}

/** The bit of `MediaQueryList` [watchDpr] uses. */
export interface ResolutionQuery {
  addEventListener(type: 'change', fn: () => void): void;
  removeEventListener(type: 'change', fn: () => void): void;
}

/**
 * Call `onChange(dpr)` whenever the device pixel ratio changes with no CSS resize (the window
 * moved to a monitor of another scale, or browser zoom). A resolution query matches one ratio
 * only, so each change re-registers for the new one. Returns the unsubscribe.
 */
export function watchDpr(
  win: { devicePixelRatio: number; matchMedia?(q: string): ResolutionQuery },
  onChange: (dpr: number) => void,
): () => void {
  let mq: ResolutionQuery | undefined;
  const listen = () => {
    mq = win.matchMedia?.(`(resolution: ${win.devicePixelRatio || 1}dppx)`);
    mq?.addEventListener('change', fire);
  };
  function fire() {
    mq?.removeEventListener('change', fire);
    onChange(win.devicePixelRatio || 1);
    listen();
  }
  listen();
  return () => mq?.removeEventListener('change', fire);
}

/**
 * Whether attribute changes may have changed the colours `el` resolves: one on <html> (theme,
 * tier) or on an element that contains `el` (a card's own accent). Anything else (the rest of
 * the page) can't, so the display doesn't re-read styles for it.
 */
export function stylesMayChange(records: readonly { target: unknown }[], el: { contains?: unknown }, root: unknown): boolean {
  return records.some((r) => {
    const t = r.target as { contains?(n: unknown): boolean };
    return t === root || (typeof t.contains === 'function' && t.contains(el));
  });
}

export interface DotDisplay {
  /** Show the best fitting of these frames (same content, different layouts). */
  show(frames: readonly Frame[]): void;
  destroy(): void;
}

/**
 * Run a dot display on `canvas`. It follows the canvas size (device pixels), the theme colours
 * and quality tier (`data-tier` on <html>: glow at tier 1 only), and draws nothing while the
 * page is hidden. Animation frames run only while dots are moving.
 */
export function dotDisplay(canvas: HTMLCanvasElement): DotDisplay {
  const root = document.documentElement;
  // Invisible elements beside the canvas whose computed `color` is each dot colour.
  const probe = () => {
    const el = document.createElement('i');
    el.setAttribute('aria-hidden', 'true');
    el.style.cssText = 'position:absolute;width:0;height:0;overflow:hidden;pointer-events:none';
    canvas.after(el);
    return el;
  };
  const probes = { lit: probe(), glow: probe(), unlit: probe() };
  const painter = new DotCanvas(canvas);
  const reduce = window.matchMedia?.('(prefers-reduced-motion: reduce)');
  let frames: readonly Frame[] = [];
  let cssW = 0;
  let cssH = 0;
  let dirty = false;
  let raf = 0;
  let seen = '';

  const engine = new DotEngine({
    paint: (levels, cols, rows) => {
      if (document.hidden) dirty = true;
      else painter.draw(levels, cols, rows);
    },
    schedule: (cb) => { raf = requestAnimationFrame(() => { raf = 0; cb(); }); },
    now: () => performance.now(),
    animate: () => !reduce?.matches,
  });

  /**
   * Re-read the colours if the computed ones changed (theme, per-card accent, tier). Runs at
   * start and when an attribute that can change them changes, never per frame or per tick: each
   * read forces a style recalc.
   */
  function restyle(force = false) {
    const light = root.dataset.scheme === 'light';
    const css = dotColors(light);
    probes.lit.style.color = css.lit;
    probes.glow.style.color = css.glow;
    probes.unlit.style.color = css.unlit;
    const lit = getComputedStyle(probes.lit).color;
    const glow = getComputedStyle(probes.glow).color;
    const unlit = getComputedStyle(probes.unlit).color;
    const key = `${lit}|${glow}|${unlit}|${root.dataset.tier}|${root.dataset.scheme}`;
    if (!force && key === seen) return;
    seen = key;
    const changed = painter.style({
      lit: plainColor(lit),
      glow: (root.dataset.tier ?? '1') === '1' ? plainColor(glow) : null,
      unlit: plainColor(unlit),
      light,
    });
    if (changed) engine.repaint();
  }

  function pick() {
    if (frames.length && cssW > 0 && cssH > 0) engine.set(pickFrame(frames, cssW, cssH));
  }

  function resize() {
    cssW = canvas.clientWidth;
    cssH = canvas.clientHeight;
    painter.size(cssW, cssH, window.devicePixelRatio || 1);
    pick();
    engine.repaint();
  }
  const ro = new ResizeObserver(resize);
  ro.observe(canvas);
  const unwatchDpr = watchDpr(window, resize);

  // Theme and tier live on <html>; a card's accent on the card. Both are inline styles or data
  // attributes, so attribute changes on the canvas's ancestors cover every colour source.
  let pending = false;
  const mo = new MutationObserver((records) => {
    if (pending || !stylesMayChange(records, canvas, root)) return;
    pending = true;
    queueMicrotask(() => { pending = false; restyle(); });
  });
  mo.observe(root, { attributes: true, subtree: true, attributeFilter: ['style', 'class', 'data-tier', 'data-scheme'] });

  const onVisible = () => {
    if (!document.hidden && dirty) {
      dirty = false;
      engine.repaint();
    }
  };
  document.addEventListener('visibilitychange', onVisible);

  restyle(true);

  return {
    show(f) {
      frames = f;
      pick();
    },
    destroy() {
      ro.disconnect();
      mo.disconnect();
      unwatchDpr();
      document.removeEventListener('visibilitychange', onVisible);
      if (raf) cancelAnimationFrame(raf);
      for (const el of Object.values(probes)) el.remove();
    },
  };
}
