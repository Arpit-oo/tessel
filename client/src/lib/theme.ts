/**
 * Theme engine: the snapshot's resolved theme → CSS variables and attributes on the root element,
 * plus the colour helpers behind "accent from wallpaper / album art".
 *
 * Variables: --accent --on-accent --radius --gap --font --tile-opacity --blur --icon-scale --text --muted.
 * Light themes also get --accent-ink (accent darkened until it reads on light surfaces).
 * Attributes: data-tile-style (glass|solid|outline|minimal|ink|candy|glow), data-scheme (dark|light, from the
 * text colour), data-labels (on|off). Everything derived (glow, edges, glass fill) is in theme.css.
 */
import type { Theme, Wallpaper } from './protocol';
import { pickTint } from './widgets';

export const DEFAULT_ACCENT = '#7c5cff';
const DEFAULT_TEXT = '#f3f3f6';
const DEFAULT_MUTED = '#f3f3f694';

/** Bundled fonts (package.json @fontsource/*). Anything else falls back to the first. */
export const FONTS = ['Plus Jakarta Sans', 'DM Sans', 'Space Grotesk', 'JetBrains Mono'] as const;

export function fontStack(name: string): string {
  const font = (FONTS as readonly string[]).includes(name) ? name : FONTS[0];
  const generic = font === 'JetBrains Mono' ? 'ui-monospace, monospace' : 'system-ui, sans-serif';
  return `"${font}", "Plus Jakarta Sans", ${generic}`;
}

const HEX = /^#([0-9a-f]{3,4}|[0-9a-f]{6}|[0-9a-f]{8})$/i;

/** A CSS colour we can safely put in a custom property, else `fallback`. */
export function safeColor(c: string | null | undefined, fallback: string): string {
  if (!c) return fallback;
  if (typeof CSS !== 'undefined' && typeof CSS.supports === 'function') return CSS.supports('color', c) ? c : fallback;
  return HEX.test(c) ? c : fallback;
}

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, Number.isFinite(v) ? v : lo));

export function applyTheme(t: Theme, root: HTMLElement): void {
  const set = (k: string, v: string) => root.style.setProperty(k, v);
  const text = safeColor(t.text, DEFAULT_TEXT);
  const accent = safeColor(t.accent, DEFAULT_ACCENT);
  set('--accent', accent);
  // Ink on accent fills (Allow button, badges): dark on a light accent (Mono), else white.
  set('--on-accent', inkOn(accent));
  set('--radius', `${clamp(t.radius, 0, 64)}px`);
  set('--gap', `${clamp(t.gap, 0, 48)}px`);
  set('--font', fontStack(t.font));
  set('--tile-opacity', String(clamp(t.tile_opacity, 0, 1)));
  set('--blur', `${clamp(t.blur, 0, 64)}px`);
  set('--icon-scale', String(clamp(t.icon_scale, 0.5, 2)));
  set('--text', text);
  set('--muted', safeColor(t.muted, DEFAULT_MUTED));
  root.setAttribute('data-tile-style', t.tile_style);
  root.setAttribute('data-labels', t.labels ? 'on' : 'off');
  // Dark ink means a light theme (Paper): surfaces, edges and shadows flip in theme.css.
  const light = !isLightColor(text);
  root.setAttribute('data-scheme', light ? 'light' : 'dark');
  // Accent-coloured text (pins, gauge arcs, the pressed icon) on light surfaces: a pale accent
  // (Blob's peach) is darkened until it reads. Dark themes keep theme.css's own mix.
  if (light) set('--accent-ink', readableInk(accent, LIGHT_SURFACES));
  else root.style.removeProperty('--accent-ink');
}

/** The lightest surfaces a light theme draws text on (card, paper background, Blob's cream). */
const LIGHT_SURFACES = ['#ffffff', '#f2ede3', '#fbf8f1'];

/** `c` darkened (at least as much as theme.css's 15% black) until it reaches 4.5:1 on every `bgs`. */
export function readableInk(c: string, bgs: readonly string[]): string {
  const base = parseHex(c) ? c : DEFAULT_ACCENT;
  for (let t = 0.15; t < 1; t += 0.05) {
    const ink = mixHex(base, '#000000', t);
    if (bgs.every((bg) => contrast(ink, bg) >= 4.5)) return ink;
  }
  return '#000000';
}

// ── Card styles ──────────────────────────────────────────────────────────────

/**
 * Candy cards: four solid blocks (coral, sunflower, deep teal, butter cream) with the ink that
 * reads on each. Tile.svelte draws them; each fill/ink pair is >= 4.5:1, muted text too.
 */
export const CANDY: readonly { fill: string; ink: string }[] = [
  { fill: '#ef6f8e', ink: '#22101a' },
  { fill: '#f7b733', ink: '#22101a' },
  { fill: '#1b6f64', ink: '#fbf6dc' },
  { fill: '#fbf6dc', ink: '#22101a' },
];
/** Share of ink in a candy card's muted text (the rest is the fill): `color-mix(in srgb, ...)`. */
export const CANDY_MUTED = 0.88;

/** Which candy colour a card at `pos` gets: no two touching cards (sides or corners) match. */
export function candySwatch([x, y]: readonly [number, number]): number {
  return (((x + 2 * y) % 4) + 4) % 4;
}

/**
 * The colour a pattern wallpaper (drip, sparkle) draws its shapes in: the first gradient stop that
 * stands out from the base colour (>= 3:1), else cream on dark / ink on light.
 */
export function patternInk(w: Pick<Wallpaper, 'color' | 'gradient'>): string {
  const base = parseHex(w.color) ? w.color : '#0b0b10';
  const stop = w.gradient.find((c) => parseHex(c) && contrast(c, base) >= 3);
  if (stop) return stop;
  return isLightColor(base) ? '#111111' : '#f6f1e7';
}

/** The accent to paint with, after `accent_from`. Falls back to the manual accent. */
export function resolveAccent(
  t: Theme,
  src: { wallpaper: Wallpaper; albumPalette?: readonly string[] | null; imageAccent?: string | null },
): string {
  const manual = safeColor(t.accent, DEFAULT_ACCENT);
  if (t.accent_from === 'album_art') return pickTint(src.albumPalette) ?? manual;
  if (t.accent_from === 'wallpaper') {
    const w = src.wallpaper;
    switch (w.kind) {
      case 'image': return src.imageAccent ?? manual;
      case 'album_art': return pickTint(src.albumPalette) ?? manual;
      case 'gradient':
      case 'live': return pickTint(w.gradient) ?? manual;
      case 'color': return pickTint([w.color]) ?? manual;
      default: return manual;
    }
  }
  return manual;
}

// ── Colour maths ─────────────────────────────────────────────────────────────

export function parseHex(hex: string): [number, number, number] | null {
  if (!HEX.test(hex)) return null;
  let h = hex.slice(1);
  if (h.length <= 4) h = [...h].map((c) => c + c).join('');
  return [0, 2, 4].map((i) => parseInt(h.slice(i, i + 2), 16)) as [number, number, number];
}

export function toHex([r, g, b]: readonly number[]): string {
  return '#' + [r, g, b].map((v) => Math.round(clamp(v, 0, 255)).toString(16).padStart(2, '0')).join('');
}

/** WCAG relative luminance of an sRGB colour (0..1). */
export function luminance([r, g, b]: readonly number[]): number {
  const lin = (v: number) => {
    const c = v / 255;
    return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
}

/** WCAG contrast ratio between two colours (1..21); unparseable colours count as 1. */
export function contrast(a: string, b: string): number {
  const ca = parseHex(a);
  const cb = parseHex(b);
  if (!ca || !cb) return 1;
  const [hi, lo] = [luminance(ca), luminance(cb)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

const INK_LIGHT = '#ffffff';
const INK_DARK = '#111318';
/**
 * Text colour for an accent-coloured fill: white or the theme's near-black, whichever reads
 * better; for mid-luminance accents where neither reaches 4.5:1, pure black (which always
 * does when white doesn't).
 */
export function inkOn(fill: string): string {
  if (!parseHex(fill)) return INK_LIGHT;
  const light = contrast(fill, INK_LIGHT);
  const dark = contrast(fill, INK_DARK);
  const best = light >= dark ? INK_LIGHT : INK_DARK;
  if (Math.max(light, dark) >= 4.5) return best;
  return '#000000';
}

/**
 * Text colour for a card: its own `fg`, else (when it has its own `bg`) ink that reads on that bg,
 * else null = the theme's text. A hand-picked dark card must stay readable on the light Paper theme.
 */
export function tileInk(bg: string | null, fg: string | null): string | null {
  if (fg) return fg;
  return bg && parseHex(bg) ? inkOn(bg) : null;
}

/** Light enough to carry dark text. Unparseable colours count as light (the dark default). */
export function isLightColor(c: string): boolean {
  const rgb = parseHex(c);
  return rgb ? luminance(rgb) > 0.4 : true;
}

/** Scale a colour's saturation around its own luma (1 = unchanged, 0 = grey). */
export function saturateHex(hex: string, s: number): string {
  const rgb = parseHex(hex);
  if (!rgb) return hex;
  const l = 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2];
  return toHex(rgb.map((v) => l + (v - l) * s));
}

/** Mix two hex colours (`t` = share of `b`). */
export function mixHex(a: string, b: string, t: number): string {
  const x = parseHex(a) ?? [0, 0, 0];
  const y = parseHex(b) ?? [0, 0, 0];
  return toHex(x.map((v, i) => v + (y[i] - v) * t));
}

/**
 * The accent hidden in an image's pixels (RGBA): pixels are bucketed by hue (12 bins) weighted by
 * how colourful they are; the heaviest bucket's average colour, lifted to an accent-like
 * lightness. Greys and near-blacks are ignored; an all-grey image gives `null`.
 */
export function dominantColor(px: Uint8ClampedArray): string | null {
  const BINS = 12;
  const w = new Float64Array(BINS);
  const sum = Array.from({ length: BINS }, () => [0, 0, 0]);
  for (let i = 0; i + 3 < px.length; i += 4) {
    if (px[i + 3] < 128) continue;
    const r = px[i], g = px[i + 1], b = px[i + 2];
    const max = Math.max(r, g, b), min = Math.min(r, g, b);
    const chroma = (max - min) / 255;
    if (chroma < 0.12 || max < 40) continue;
    let h: number;
    if (max === r) h = ((g - b) / (max - min) + 6) % 6;
    else if (max === g) h = (b - r) / (max - min) + 2;
    else h = (r - g) / (max - min) + 4;
    const bin = Math.floor((h / 6) * BINS) % BINS;
    const weight = chroma * chroma;
    w[bin] += weight;
    sum[bin][0] += r * weight;
    sum[bin][1] += g * weight;
    sum[bin][2] += b * weight;
  }
  let best = -1;
  for (let i = 0; i < BINS; i++) if (w[i] > 0 && (best < 0 || w[i] > w[best])) best = i;
  if (best < 0) return null;
  const avg = sum[best].map((v) => v / w[best]);
  // Through pickTint: same lightness/saturation rules as the album-art accent.
  return pickTint([toHex(avg)]) ?? toHex(avg);
}

/** Sample an image (by URL) for its accent. Resolves `null` if it can't be read. */
export async function pickAccent(src: string): Promise<string | null> {
  try {
    const img = new Image();
    img.crossOrigin = 'anonymous';
    img.decoding = 'async';
    img.src = src;
    await img.decode();
    const size = 48;
    const canvas = document.createElement('canvas');
    canvas.width = canvas.height = size;
    const ctx = canvas.getContext('2d', { willReadFrequently: true });
    if (!ctx) return null;
    ctx.drawImage(img, 0, 0, size, size);
    return dominantColor(ctx.getImageData(0, 0, size, size).data);
  } catch {
    return null;
  }
}

/**
 * Four colours for a live shader: deep base, mid, highlight, accent. From the wallpaper's gradient
 * stops when it has them, else derived from the accent. Saturation is applied in the shader.
 */
export function livePalette(w: Wallpaper, accent: string): [string, string, string, string] {
  const a = safeColor(accent, DEFAULT_ACCENT);
  const acc = parseHex(a) ? a : DEFAULT_ACCENT;
  const g = w.gradient.filter((c) => parseHex(c));
  // The highlight must differ from the accent, or the shader collapses to a single hue.
  const highlight = (c: string) => (colorDistance(c, acc) < 70 ? rotateHue(acc, -55) : c);
  if (g.length >= 3) return [g[0], g[1], highlight(g[2]), acc];
  if (g.length === 2) return [g[0], g[1], rotateHue(acc, -55), acc];
  const base = parseHex(w.color) ? w.color : '#0b0b10';
  return [mixHex(base, '#000000', 0.2), mixHex(base, acc, 0.22), rotateHue(acc, -55), acc];
}

/** Euclidean distance between two hex colours in RGB (0..441). */
export function colorDistance(a: string, b: string): number {
  const x = parseHex(a) ?? [0, 0, 0];
  const y = parseHex(b) ?? [0, 0, 0];
  return Math.hypot(x[0] - y[0], x[1] - y[1], x[2] - y[2]);
}

/** Rotate a colour's hue by `deg`, keeping its lightness and saturation. */
export function rotateHue(hex: string, deg: number): string {
  const c = parseHex(hex);
  if (!c) return hex;
  const [r, g, b] = c.map((v) => v / 255);
  const max = Math.max(r, g, b), min = Math.min(r, g, b);
  const l = (max + min) / 2;
  const d = max - min;
  if (d === 0) return hex;
  const s = d / (1 - Math.abs(2 * l - 1));
  let h = max === r ? ((g - b) / d + 6) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
  h = (((h * 60 + deg) % 360) + 360) % 360;
  const k = (n: number) => (n + h / 30) % 12;
  const a = s * Math.min(l, 1 - l);
  const f = (n: number) => l - a * Math.max(-1, Math.min(k(n) - 3, 9 - k(n), 1));
  return toHex([f(0) * 255, f(8) * 255, f(4) * 255]);
}
