/**
 * Still "live" wallpapers: SVG patterns painted once as a CSS background (no canvas, no frames),
 * so they cost nothing on a Galaxy Tab A8. Shapes are drawn in the wallpaper's pattern ink
 * (lib/theme.ts patternInk) over its colour.
 *
 * - drip: a band of colour along the top edge with blobby drips melting down from it. The band
 *   is sized in px (not %), so the top bar always sits on it whatever the screen height.
 * - sparkle: faint four-point stars scattered over the colour.
 */
import type { LiveKind } from '../lib/protocol';

export type PatternKind = Extract<LiveKind, 'drip' | 'sparkle'>;

export function isPattern(live: LiveKind | null | undefined): live is PatternKind {
  return live === 'drip' || live === 'sparkle';
}

const DRIP_W = 880;
const DRIP_H = 320;
/** Depth of the solid band (px) the drips hang from: covers the top bar plus the parallax travel. */
export const DRIP_BAND = 124;

/** Drips from right to left: centre x, width, how far down the drip reaches. */
const DRIPS: readonly [number, number, number][] = [
  [812, 36, 196],
  [700, 50, 272],
  [574, 30, 172],
  [452, 44, 238],
  [318, 34, 184],
  [196, 52, 286],
  [74, 38, 214],
];
const DROPS: readonly [number, number, number][] = [
  [700, 302, 9],
  [196, 312, 7],
  [452, 266, 6],
];

/** The band's bottom edge, right to left, sagging between drips and dropping into each. */
function dripPath(): string {
  const B = DRIP_BAND;
  const r = 16;
  let d = `M0 0H${DRIP_W}V${B}`;
  let cur = DRIP_W;
  for (const [x, w, len] of DRIPS) {
    const right = x + w / 2;
    const left = x - w / 2;
    const end = len - w / 2;
    d += `Q${(cur + right + r) / 2} ${B + 12} ${right + r} ${B}`;
    d += `Q${right} ${B} ${right} ${B + r}`;
    d += `V${end}A${w / 2} ${w / 2} 0 0 1 ${left} ${end}`;
    d += `V${B + r}Q${left} ${B} ${left - r} ${B}`;
    cur = left - r;
  }
  return `${d}Q${cur / 2} ${B + 12} 0 ${B}Z`;
}
const DRIP_PATH = dripPath();

/** A concave four-point star, the reference's sparkle motif. */
function star(cx: number, cy: number, s: number): string {
  return `M${cx} ${cy - s}Q${cx} ${cy} ${cx + s} ${cy}Q${cx} ${cy} ${cx} ${cy + s}Q${cx} ${cy} ${cx - s} ${cy}Q${cx} ${cy} ${cx} ${cy - s}Z`;
}
const SPARKLE_W = 280;
const SPARKLE_PATH = [star(54, 62, 15), star(80, 92, 6), star(198, 128, 10), star(120, 214, 12), star(238, 34, 6)].join('');

const svg = (w: number, h: number, body: string) =>
  `url("data:image/svg+xml,${encodeURIComponent(`<svg xmlns='http://www.w3.org/2000/svg' width='${w}' height='${h}' viewBox='0 0 ${w} ${h}'>${body}</svg>`)}")`;

/** CSS `background` for a pattern wallpaper: `ink` shapes over `base`. `scale` shrinks it (thumbnails). */
export function patternPaint(kind: PatternKind, base: string, ink: string, scale = 1): string {
  const px = (v: number) => `${Math.round(v * scale * 10) / 10}px`;
  if (kind === 'drip') {
    const drops = DROPS.map(([x, y, r]) => `<circle cx='${x}' cy='${y}' r='${r}'/>`).join('');
    return `${svg(DRIP_W, DRIP_H, `<g fill='${ink}'><path d='${DRIP_PATH}'/>${drops}</g>`)} 0 0 / ${px(DRIP_W)} ${px(DRIP_H)} repeat-x, ${base}`;
  }
  // Thumbnails show the stars stronger, or they vanish at that size.
  const op = scale < 1 ? 0.22 : 0.1;
  return `${svg(SPARKLE_W, SPARKLE_W, `<path fill='${ink}' fill-opacity='${op}' d='${SPARKLE_PATH}'/>`)} 0 0 / ${px(SPARKLE_W)} ${px(SPARKLE_W)} repeat, ${base}`;
}
