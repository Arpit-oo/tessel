/**
 * Visualizer colours (no DOM, runs in tests). The widget resolves the theme's CSS colours to
 * rgb once (on mount and when the theme or the card's accent changes); this turns them into
 * everything a style needs: the main colour, a highlight, per-band colours for the rainbow
 * and album-palette modes, and whether the card is light (then glow must not wash out).
 */

export type RGB = [number, number, number];
export type VisColorMode = 'accent' | 'rainbow' | 'palette';

/** `#rgb`, `#rrggbb`, `rgb(…)` or `rgba(…)` → rgb (alpha dropped); `null` if unreadable. */
export function parseColor(css: string | null | undefined): RGB | null {
  if (!css) return null;
  const s = css.trim();
  let m = /^#([0-9a-f]{3})$/i.exec(s);
  if (m) return [0, 1, 2].map((i) => parseInt(m![1][i] + m![1][i], 16)) as RGB;
  m = /^#([0-9a-f]{6})([0-9a-f]{2})?$/i.exec(s);
  if (m) {
    const n = parseInt(m[1], 16);
    return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
  }
  m = /^rgba?\(\s*([\d.]+)[,\s]+([\d.]+)[,\s]+([\d.]+)/i.exec(s);
  return m ? [Math.round(+m[1]), Math.round(+m[2]), Math.round(+m[3])] : null;
}

/** Relative luminance (WCAG), 0 = black, 1 = white. */
export function luminance([r, g, b]: RGB): number {
  const f = (c: number) => {
    const v = c / 255;
    return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b);
}

export const mix = (a: RGB, b: RGB, t: number): RGB => [
  Math.round(a[0] + (b[0] - a[0]) * t),
  Math.round(a[1] + (b[1] - a[1]) * t),
  Math.round(a[2] + (b[2] - a[2]) * t),
];

export const css = (c: RGB, a = 1): string => (a >= 1 ? `rgb(${c[0]},${c[1]},${c[2]})` : `rgba(${c[0]},${c[1]},${c[2]},${Math.max(0, a).toFixed(3)})`);

/** HSL (h in degrees, s and l in 0..1) → rgb. */
export function hsl(h: number, s: number, l: number): RGB {
  const k = (n: number) => (n + h / 30) % 12;
  const a = s * Math.min(l, 1 - l);
  const f = (n: number) => l - a * Math.max(-1, Math.min(k(n) - 3, 9 - k(n), 1));
  return [Math.round(f(0) * 255), Math.round(f(8) * 255), Math.round(f(4) * 255)];
}

export interface VisPalette {
  /** Light card (dark text): no additive glow, deeper colours. */
  light: boolean;
  /** Main colour (the accent, made readable on light cards). */
  base: RGB;
  /** Highlight: tips, peaks, hot cores. */
  hi: RGB;
  /** Deep end of gradients. */
  deep: RGB;
  text: RGB;
  muted: RGB;
  /** Every band the same colour (accent mode, or no album palette). */
  uniform: boolean;
  /** One colour per band (all `base` when uniform). */
  bands: RGB[];
}

/**
 * Colours for a visualizer from the resolved theme: `accent` (the card's accent or vis ink),
 * `text` (the card's text colour: dark text means a light card) and `muted`. `palette` is the
 * album art's colours (hex), used in palette mode.
 */
export function visPalette(
  o: { accent: RGB; text: RGB; muted: RGB; mode: VisColorMode; palette?: readonly string[] | null },
  n = 48,
): VisPalette {
  const light = luminance(o.text) < 0.4;
  // On light cards a pale accent would vanish: pull it toward the ink until it reads.
  let base = o.accent;
  if (light) {
    for (let i = 0; i < 6 && luminance(base) > 0.3; i++) base = mix(base, o.text, 0.22);
  }
  const hi = light ? mix(base, o.text, 0.3) : mix(base, [255, 255, 255], 0.55);
  const deep = light ? mix(base, [255, 255, 255], 0.35) : mix(base, [0, 0, 0], 0.45);
  const pal = (o.palette ?? []).map(parseColor).filter((c): c is RGB => c != null);
  let bands: RGB[];
  let uniform = false;
  if (o.mode === 'rainbow') {
    bands = Array.from({ length: n }, (_, i) => hsl(345 - (i / (n - 1)) * 300, light ? 0.78 : 0.95, light ? 0.42 : 0.62));
  } else if (o.mode === 'palette' && pal.length >= 1) {
    const stops = pal.length === 1 ? [pal[0], light ? mix(pal[0], o.text, 0.4) : mix(pal[0], [255, 255, 255], 0.5)] : pal;
    bands = Array.from({ length: n }, (_, i) => {
      const x = (i / (n - 1)) * (stops.length - 1);
      const j = Math.min(stops.length - 2, Math.floor(x));
      let c = mix(stops[j], stops[j + 1], x - j);
      // Album colours can be anything: keep them readable on the card.
      if (light) for (let k = 0; k < 6 && luminance(c) > 0.3; k++) c = mix(c, o.text, 0.22);
      else for (let k = 0; k < 6 && luminance(c) < 0.12; k++) c = mix(c, [255, 255, 255], 0.2);
      return c;
    });
  } else {
    bands = Array.from({ length: n }, () => base);
    uniform = true;
  }
  return { light, base, hi, deep, text: o.text, muted: o.muted, uniform, bands };
}
