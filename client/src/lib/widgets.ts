/** Widget helpers shared by the deck and the widget components. Pure (no DOM, no Svelte state). */
import type { Has } from './gesture';
import type { TileView, WidgetKind } from './protocol';

// ── Press targets ────────────────────────────────────────────────────────────

/** Sub-targets the host accepts as `"<tile>#<sub>"` (crates/tessel-host widgets::SUB_TARGETS). */
export const SUB_TARGETS = ['prev', 'play', 'next', 'mute', 'm1', 'm5', 'm10', 'm25', 'sw'] as const;
export type SubTarget = (typeof SUB_TARGETS)[number];

/** A timer's chips: countdown lengths and the stopwatch (host timer::Preset). */
export const TIMER_PRESETS: readonly { sub: SubTarget; minutes: number | null; label: string }[] = [
  { sub: 'm1', minutes: 1, label: '1' },
  { sub: 'm5', minutes: 5, label: '5' },
  { sub: 'm10', minutes: 10, label: '10' },
  { sub: 'm25', minutes: 25, label: '25' },
  { sub: 'sw', minutes: null, label: 'Stopwatch' },
];

const SUBS_OF: Partial<Record<WidgetKind['kind'], readonly SubTarget[]>> = {
  now_playing: ['prev', 'play', 'next'],
  volume: ['mute'],
  timer: TIMER_PRESETS.map((p) => p.sub),
};

/**
 * A clock card's timer face (host widgets::CLOCK_FACE): `"<clock tile>#timer"` is shown, pressed
 * and fed like a timer tile, starting as a 5-minute countdown.
 */
export const CLOCK_FACE = '#timer';
/** What a clock card's timer face counts before a chip is picked (host timer::CLOCK_FACE_TIMER). */
export const CLOCK_FACE_TIMER = { kind: 'timer', minutes: 5, mode: 'countdown' } as const satisfies WidgetKind;
/** The clock card's clock/timer switch: handled here, never sent to the host. */
export const FACE_SWITCH = '#view';

const TAP: Has = { tap: true, long: false, double: false, hold: false };
const NONE: Has = { tap: false, long: false, double: false, hold: false };

/** `"home/0,0#next"` → `["home/0,0", "next"]`; anything else is a plain tile id. */
export function splitSub(id: string): [string, SubTarget | null] {
  const i = id.lastIndexOf('#');
  if (i < 0) return [id, null];
  const sub = id.slice(i + 1);
  return (SUB_TARGETS as readonly string[]).includes(sub) ? [id.slice(0, i), sub as SubTarget] : [id, null];
}

/**
 * Triggers for a press on `tile` (or one of its sub-targets). Sub-targets are tap-only; a timer
 * tile itself takes tap (start/pause) and long (reset) on top of anything configured.
 */
export function widgetHas(tile: TileView, sub: SubTarget | null): Has | undefined {
  const w = tile.widget;
  if (sub) return w && SUBS_OF[w.kind]?.includes(sub) ? TAP : undefined;
  if (w?.kind === 'timer') return { ...tile.has, tap: true, long: true };
  // Tapping a gauge opens the Processes sheet (unless the card has its own tap action).
  if (w?.kind === 'gauge') return { ...tile.has, tap: true };
  // Tapping a lyrics card opens the lyrics screen (unless it has its own tap action).
  if (w?.kind === 'lyrics') return { ...tile.has, tap: true };
  return tile.has;
}

/**
 * Triggers for any press id on the deck: a tile, a widget sub-target, a clock card's timer face
 * (`"<tile>#timer"`, and its chips `"<tile>#timer#m5"`) or its face switch (`"<tile>#view"`).
 */
export function pressHas(id: string, tileOf: (id: string) => TileView | undefined): Has | undefined {
  if (id.endsWith(FACE_SWITCH)) {
    return tileOf(id.slice(0, -FACE_SWITCH.length))?.widget?.kind === 'clock' ? TAP : undefined;
  }
  const [target, sub] = splitSub(id);
  if (target.endsWith(CLOCK_FACE)) {
    const t = tileOf(target.slice(0, -CLOCK_FACE.length));
    return t?.widget?.kind === 'clock' ? widgetHas({ ...t, has: NONE, widget: CLOCK_FACE_TIMER }, sub) : undefined;
  }
  const t = tileOf(target);
  return t ? widgetHas(t, sub) : undefined;
}

// ── Visible widgets ──────────────────────────────────────────────────────────

/**
 * Reserved `visible` entry (host widgets::NOW_PLAYING_FEED): now-playing data with no
 * now-playing card on screen, for the album-art wallpaper and accent. Arrives as a `widget`
 * message for this id.
 */
export const NOW_PLAYING_FEED = '@now_playing';

/**
 * The `visible` list: widget tiles on screen (none while the page is hidden or the agents screen
 * is up; only now playing under the screensaver), plus the now-playing feed when the look needs
 * album art and no now-playing card already brings it.
 */
export function visibleWidgets(o: {
  shown: readonly TileView[];
  onDeck: boolean;
  hidden: boolean;
  asleep: boolean;
  needsArt: boolean;
  /** Clock cards turned to their timer face: their `#timer` face is what's on screen. */
  timerFaces?: ReadonlySet<string>;
}): string[] {
  if (o.hidden) return [];
  let tiles = o.onDeck ? o.shown.filter((t) => t.widget) : [];
  if (o.asleep) tiles = tiles.filter((t) => t.widget?.kind === 'now_playing');
  const ids = tiles.map((t) => (t.widget?.kind === 'clock' && o.timerFaces?.has(t.id) ? t.id + CLOCK_FACE : t.id));
  if (o.needsArt && !tiles.some((t) => t.widget?.kind === 'now_playing')) ids.push(NOW_PLAYING_FEED);
  return ids;
}

// ── Visualizer frames ────────────────────────────────────────────────────────

export const BANDS = 48;
const FRAME_TAG = 0x56; // 'V'

/** Binary visualizer frame (`'V'` + 48 bytes) → 48 levels in 0..1; `null` if it isn't one. */
export function decodeFrame(buf: ArrayBuffer): Float32Array | null {
  const b = new Uint8Array(buf);
  if (b.length !== BANDS + 1 || b[0] !== FRAME_TAG) return null;
  const out = new Float32Array(BANDS);
  for (let i = 0; i < BANDS; i++) out[i] = b[i + 1] / 255;
  return out;
}

// ── Slider throttle ──────────────────────────────────────────────────────────

/**
 * Leading-edge throttle: the first value goes out at once, then at most one (the latest) per
 * `ms`. `flush()` sends a value still waiting, at once (finger lifted).
 */
export function createThrottle<T>(send: (v: T) => void, ms: number) {
  let timer: ReturnType<typeof setTimeout> | undefined;
  let pending: { v: T } | null = null;
  const tick = () => {
    if (pending) {
      const { v } = pending;
      pending = null;
      send(v);
      timer = setTimeout(tick, ms);
    } else {
      timer = undefined;
    }
  };
  return {
    push(v: T) {
      if (timer === undefined) {
        send(v);
        timer = setTimeout(tick, ms);
      } else {
        pending = { v };
      }
    },
    flush() {
      clearTimeout(timer);
      timer = undefined;
      if (pending) {
        const { v } = pending;
        pending = null;
        send(v);
      }
    },
  };
}

// ── Now playing ──────────────────────────────────────────────────────────────

export interface NowPlayingWire {
  title?: string | null;
  artist?: string | null;
  album?: string | null;
  playing?: boolean;
  pos_ms?: number | null;
  dur_ms?: number | null;
  /** Data URL; absent when unchanged since the last frame to this device. */
  art?: string | null;
  art_hash?: string | null;
  palette?: string[] | null;
}

export interface NowPlayingView {
  title: string | null;
  artist: string | null;
  album: string | null;
  playing: boolean;
  posMs: number;
  durMs: number;
  /** `performance.now()`-free local receive time (Date.now), for position interpolation. */
  at: number;
  artUrl: string | null;
  artHash: string | null;
  palette: string[] | null;
}

const ART_CACHE_MAX = 8;

/** Resolve a now-playing frame against the art cache (hash → data URL). */
export function mergeNowPlaying(cache: Map<string, string>, d: NowPlayingWire, at = Date.now()): NowPlayingView {
  const hash = d.art_hash ?? null;
  if (hash && typeof d.art === 'string') {
    cache.delete(hash);
    cache.set(hash, d.art);
    while (cache.size > ART_CACHE_MAX) cache.delete(cache.keys().next().value!);
  }
  return {
    title: d.title || null,
    artist: d.artist || null,
    album: d.album || null,
    playing: !!d.playing,
    posMs: d.pos_ms ?? 0,
    durMs: d.dur_ms ?? 0,
    at,
    artUrl: hash ? cache.get(hash) ?? null : null,
    artHash: hash,
    palette: Array.isArray(d.palette) ? d.palette : null,
  };
}

/** Playback position now, extrapolated from the last frame while playing. */
export function positionAt(np: NowPlayingView, now = Date.now()): number {
  const p = np.playing ? np.posMs + (now - np.at) : np.posMs;
  return np.durMs > 0 ? Math.min(np.durMs, Math.max(0, p)) : Math.max(0, p);
}

/** "3:07", "1:02:45". */
export function formatClock(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const ss = String(s % 60).padStart(2, '0');
  return h > 0 ? `${h}:${String(m).padStart(2, '0')}:${ss}` : `${m}:${ss}`;
}

function hexToRgb(hex: string): [number, number, number] | null {
  const m = /^#?([0-9a-f]{6})$/i.exec(hex.trim());
  if (!m) return null;
  const n = parseInt(m[1], 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

function rgbToHsl([r, g, b]: [number, number, number]): [number, number, number] {
  r /= 255; g /= 255; b /= 255;
  const max = Math.max(r, g, b), min = Math.min(r, g, b);
  const l = (max + min) / 2;
  if (max === min) return [0, 0, l];
  const d = max - min;
  const s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
  const h = max === r ? (g - b) / d + (g < b ? 6 : 0) : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
  return [h / 6, s, l];
}

function hslToHex(h: number, s: number, l: number): string {
  const f = (n: number) => {
    const k = (n + h * 12) % 12;
    const a = s * Math.min(l, 1 - l);
    const c = l - a * Math.max(-1, Math.min(k - 3, 9 - k, 1));
    return Math.round(c * 255).toString(16).padStart(2, '0');
  };
  return `#${f(0)}${f(8)}${f(4)}`;
}

/**
 * The album-art colour to tint with: the most colourful palette entry, moved to a lightness that
 * glows on the dark deck. `null` when the art is all greys (callers fall back to the accent).
 */
export function pickTint(palette: readonly string[] | null | undefined): string | null {
  if (!palette) return null;
  let best: { h: number; s: number; score: number } | null = null;
  for (const hex of palette) {
    const rgb = hexToRgb(hex);
    if (!rgb) continue;
    const [h, s, l] = rgbToHsl(rgb);
    const chroma = s * (1 - Math.abs(2 * l - 1)); // 0..1
    if (s < 0.22 || chroma < 0.08) continue;
    const score = chroma + s * 0.3;
    if (!best || score > best.score) best = { h, s, score };
  }
  if (!best) return null;
  return hslToHex(best.h, Math.min(0.9, Math.max(0.55, best.s)), 0.64);
}

// ── Gauges ───────────────────────────────────────────────────────────────────

export type GaugeMetric = Extract<WidgetKind, { kind: 'gauge' }>['metric'];
export type GaugeLevel = 'normal' | 'amber' | 'red';

export interface GaugeReading {
  value: number;
  /** Fill 0..1. */
  frac: number;
  level: GaugeLevel;
  text: string;
  unit: string;
}

/** `[number, unit]` with binary prefixes: "900 B/s", "15 KB/s", "1.5 MB/s". */
export function formatRate(bps: number): [string, string] {
  const units = ['B/s', 'KB/s', 'MB/s', 'GB/s'];
  let v = Math.max(0, bps);
  let i = 0;
  while (v >= 1024 && i < units.length - 1) { v /= 1024; i++; }
  const text = i === 0 || v >= 10 ? String(Math.round(v)) : v.toFixed(1);
  return [text, units[i]];
}

const NET_FULL = 125_000_000; // 1 Gbit/s fills the ring (log scale)

function levelOf(v: number): GaugeLevel {
  return v >= 90 ? 'red' : v >= 70 ? 'amber' : 'normal';
}

/** The tile's metric out of the full gauge payload; `null` if the host doesn't report it. */
export function gaugeReading(metric: GaugeMetric, d: Record<string, unknown>): GaugeReading | null {
  const num = (k: string) => (typeof d[k] === 'number' && Number.isFinite(d[k]) ? (d[k] as number) : null);
  if (metric === 'net') {
    const down = num('net_down');
    if (down == null) return null;
    const [text, unit] = formatRate(down);
    return { value: down, frac: Math.min(1, Math.log10(1 + down) / Math.log10(1 + NET_FULL)), level: 'normal', text, unit };
  }
  const v = num(metric);
  if (v == null) return null;
  const levels = (d.levels ?? {}) as Record<string, string>;
  const lv = levels[metric];
  const level: GaugeLevel = lv === 'red' || lv === 'amber' || lv === 'normal' ? lv : levelOf(v);
  return {
    value: v,
    frac: Math.min(1, Math.max(0, v / 100)),
    level,
    text: String(Math.round(v)),
    unit: metric === 'gpu_temp' ? '°C' : '%',
  };
}

/** SVG polyline points for a sparkline in a `w`×`h` box; values scaled to `max` (or their peak). */
export function sparkPoints(values: readonly number[], w: number, h: number, max?: number): string {
  if (values.length < 2) return '';
  const top = max ?? Math.max(1e-9, ...values);
  const step = w / (values.length - 1);
  return values
    .map((v, i) => `${(i * step).toFixed(1)},${(h - Math.min(1, Math.max(0, v / top)) * h).toFixed(1)}`)
    .join(' ');
}
