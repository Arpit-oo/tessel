/**
 * Customise sheet logic: patch builders for `set_theme` / `set_wallpaper`, and the saver that
 * turns many quick changes into few ops.
 *
 * The sheet previews every change at once (an overlay App lays over the snapshot's theme and
 * wallpaper) and saves through the Editor, which takes one request at a time. The saver keeps an
 * ordered queue: a change waits 300 ms (a slider sends on release; a burst of taps collapses),
 * merges into the last queued change for the same target, and goes out only when the editor is
 * ready (nothing in flight, snapshot in). Its preview stays until the snapshot carrying it has
 * arrived, so nothing flickers back in between. A refusal drops the change (and its preview);
 * "not connected" / "still saving" keep it for the next try.
 */
import { BUSY, LOST } from './edit';
import { presetByName } from './presets';
import type { EditOp, EditResult, Orientation, Theme, Wallpaper } from './protocol';
import { mixHex, parseHex, rotateHue } from './theme';

export type ThemeScope = 'global' | 'device';
export type WallScope = 'global' | 'device' | 'page';
/** "Both" writes the scope's base keys; one orientation writes its sub-table. */
export type WallOrientation = 'both' | Orientation;
export interface WallTarget { scope: WallScope; orientation: WallOrientation; profile: string }

export type Patch = Record<string, unknown>;

export const SAVE_DELAY_MS = 300;
const RETRY_MS = 600;

// ── Patch builders ──

export type ThemeField = 'accent' | 'accent_from' | 'radius' | 'gap' | 'font' | 'tile_style' | 'tile_opacity' | 'blur' | 'labels' | 'icon_scale';

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, Number.isFinite(v) ? v : lo));
const int = (v: number, lo: number, hi: number) => Math.round(clamp(v, lo, hi));
const cent = (v: number, lo: number, hi: number) => Math.round(clamp(v, lo, hi) * 100) / 100;

/**
 * One theme key as the host stores it: whole pixels for radius / gap / blur (u32 in TOML),
 * two decimals for opacity and icon size, lower-case hex. Picking an accent colour makes the
 * accent manual again.
 */
export function themePatch<K extends ThemeField>(field: K, value: Theme[K]): Patch {
  switch (field) {
    case 'accent': return { accent: String(value).toLowerCase(), accent_from: 'manual' };
    case 'radius': return { radius: int(value as number, 0, 64) };
    case 'gap': return { gap: int(value as number, 0, 48) };
    case 'blur': return { blur: int(value as number, 0, 64) };
    case 'tile_opacity': return { tile_opacity: cent(value as number, 0, 1) };
    case 'icon_scale': return { icon_scale: cent(value as number, 0.5, 2) };
    default: return { [field]: value };
  }
}

export type WallField = 'kind' | 'live' | 'color' | 'gradient' | 'angle' | 'image' | 'dim' | 'blur' | 'saturation' | 'parallax';

/** One wallpaper key as the host stores it. Choosing a colour, gradient, photo or live style switches `kind` with it. */
export function wallpaperPatch<K extends WallField>(field: K, value: Wallpaper[K]): Patch {
  switch (field) {
    case 'color': return { kind: 'color', color: String(value).toLowerCase() };
    case 'gradient': return { kind: 'gradient', gradient: (value as string[]).map((c) => c.toLowerCase()) };
    case 'image': return { kind: 'image', image: value };
    case 'live': return { kind: 'live', live: value };
    case 'angle': return { angle: int(value as number, 0, 360) };
    case 'dim': return { dim: cent(value as number, 0, 1) };
    case 'blur': return { blur: int(value as number, 0, 64) };
    // The host allows up to 4; the wallpaper renders up to 2.
    case 'saturation': return { saturation: cent(value as number, 0, 2) };
    default: return { [field]: value };
  }
}

// ── Ops ──

export function themeOp(scope: ThemeScope, patch: Patch, preset?: string): EditOp {
  return preset ? { op: 'set_theme', scope, preset, patch } : { op: 'set_theme', scope, patch };
}

/** A preset tap: the host clears the scope's explicit theme keys and sets the preset — nothing else. */
export function presetOp(scope: ThemeScope, name: string): EditOp {
  return themeOp(scope, {}, name);
}

/** `profile` only for a page wallpaper; no `orientation` for "Both". */
export function wallpaperOp(t: WallTarget, patch: Patch): EditOp {
  return {
    op: 'set_wallpaper',
    scope: t.scope,
    ...(t.scope === 'page' ? { profile: t.profile } : {}),
    ...(t.orientation !== 'both' ? { orientation: t.orientation } : {}),
    patch,
  };
}

// ── Changes and their preview ──

export type LookChange =
  | { kind: 'theme'; scope: ThemeScope; preset?: string; patch: Patch }
  | { kind: 'wallpaper'; target: WallTarget; patch: Patch };

/** What App lays over the snapshot's resolved look while changes are on their way. */
export interface LookOverlay {
  theme: Partial<Theme>;
  wallpaper: { landscape: Partial<Wallpaper>; portrait: Partial<Wallpaper> };
}

export const emptyOverlay = (): LookOverlay => ({ theme: {}, wallpaper: { landscape: {}, portrait: {} } });

export function isEmptyOverlay(o: LookOverlay): boolean {
  return Object.keys(o.theme).length === 0 && Object.keys(o.wallpaper.landscape).length === 0
    && Object.keys(o.wallpaper.portrait).length === 0;
}

function changeOp(c: LookChange): EditOp {
  return c.kind === 'theme' ? themeOp(c.scope, c.patch, c.preset) : wallpaperOp(c.target, c.patch);
}

/** Changes with the same key go to the same table, so they can merge into one op. */
function changeKey(c: LookChange): string {
  if (c.kind === 'theme') return `theme:${c.scope}`;
  const t = c.target;
  return `wall:${t.scope}:${t.orientation}:${t.scope === 'page' ? t.profile : ''}`;
}

function layOver(o: LookOverlay, c: LookChange) {
  if (c.kind === 'theme') {
    if (c.preset) Object.assign(o.theme, presetByName(c.preset)?.theme ?? {});
    Object.assign(o.theme, c.patch);
    return;
  }
  const sides: Orientation[] = c.target.orientation === 'both' ? ['landscape', 'portrait'] : [c.target.orientation];
  for (const s of sides) Object.assign(o.wallpaper[s], c.patch);
}

interface Entry {
  key: string;
  change: LookChange;
  /** queued → sent → saved (waiting for its snapshot) → gone. */
  state: 'queued' | 'sent' | 'saved';
  rev?: number;
}

export class LookSaver {
  #entries: Entry[] = [];
  /** A value being dragged: previewed, not saved. */
  #transient: LookChange | null = null;
  #timer: ReturnType<typeof setTimeout> | null = null;
  #retry: ReturnType<typeof setTimeout> | null = null;
  /** The debounce has run out since the last change. */
  #due = false;
  onchange: (() => void) | null = null;

  constructor(private o: {
    /** Send one op (Editor.sendEdit, quietly); resolves with the host's answer or a refusal. */
    send: (op: EditOp) => Promise<EditResult>;
    /** The editor would take a request now. */
    ready: () => boolean;
    /** The snapshot for config revision `rev` has arrived. */
    hasSnapshot: (rev: number | undefined) => boolean;
    onError: (msg: string) => void;
    delayMs?: number;
  }) {}

  /** Changes not yet confirmed by a snapshot (queued, in flight, or saved). */
  get pending(): number {
    return this.#entries.length;
  }

  /** Show `change` now without saving it (a slider mid-drag). */
  preview(change: LookChange) {
    this.#transient = change;
    this.onchange?.();
  }

  /** Drop the drag preview (cancelled drag). */
  endPreview() {
    if (!this.#transient) return;
    this.#transient = null;
    this.onchange?.();
  }

  /** Save `change` (after the debounce), previewing it until its snapshot is in. */
  push(change: LookChange) {
    this.#transient = null;
    const key = changeKey(change);
    const last = this.#entries.at(-1);
    if (last && last.state === 'queued' && last.key === key) {
      if (change.kind === 'theme' && change.preset) last.change = { ...change, patch: { ...change.patch } };
      else last.change = { ...last.change, patch: { ...last.change.patch, ...change.patch } } as LookChange;
    } else {
      this.#entries.push({ key, change: { ...change, patch: { ...change.patch } } as LookChange, state: 'queued' });
    }
    this.#due = false;
    if (this.#timer) clearTimeout(this.#timer);
    this.#timer = setTimeout(() => {
      this.#timer = null;
      this.#due = true;
      this.#pump();
    }, this.o.delayMs ?? SAVE_DELAY_MS);
    this.onchange?.();
  }

  /** Send what's queued without waiting for the debounce (the sheet closed). */
  flush() {
    if (this.#timer) clearTimeout(this.#timer);
    this.#timer = null;
    this.#due = true;
    this.#pump();
  }

  /** The editor's state or the snapshot changed: confirm saved changes, send the next one. */
  kick() {
    const before = this.#entries.length;
    this.#entries = this.#entries.filter((e) => !(e.state === 'saved' && this.o.hasSnapshot(e.rev)));
    if (this.#entries.length !== before) this.onchange?.();
    this.#pump();
  }

  overlay(): LookOverlay {
    const o = emptyOverlay();
    for (const e of this.#entries) layOver(o, e.change);
    if (this.#transient) layOver(o, this.#transient);
    return o;
  }

  dispose() {
    if (this.#timer) clearTimeout(this.#timer);
    if (this.#retry) clearTimeout(this.#retry);
    this.#timer = this.#retry = null;
  }

  #pump() {
    if (!this.#due || this.#entries.some((e) => e.state === 'sent')) return;
    const next = this.#entries.find((e) => e.state === 'queued');
    if (!next || !this.o.ready()) return;
    next.state = 'sent';
    this.o.send(changeOp(next.change)).then((r) => this.#done(next, r));
  }

  #done(e: Entry, r: EditResult) {
    if (r.ok) {
      e.state = 'saved';
      e.rev = r.rev;
    } else if (r.msg === LOST || r.msg === BUSY) {
      // Never reached the host (or the answer was lost with the connection): try again once the
      // editor is ready — set_theme / set_wallpaper patches are safe to repeat.
      e.state = 'queued';
      if (this.#retry) clearTimeout(this.#retry);
      this.#retry = setTimeout(() => { this.#retry = null; this.kick(); }, RETRY_MS);
      this.onchange?.();
      return;
    } else {
      this.#entries = this.#entries.filter((x) => x !== e);
      this.o.onError(r.msg ?? 'That change was not saved.');
    }
    this.kick();
    this.onchange?.();
  }
}

// ── Thumbnails ──

const rgba = (hex: string, a: number) => {
  const c = parseHex(hex) ?? [0, 0, 0];
  return `rgb(${c[0]} ${c[1]} ${c[2]} / ${a})`;
};

/**
 * A CSS background that reads as wallpaper `w` at thumbnail size (preset cards, wallpaper kind
 * tiles). Pictures are drawn by the caller over this; it stands in while they load.
 */
export function wallPaint(
  w: Pick<Wallpaper, 'kind' | 'color' | 'gradient'> & { angle?: number; live?: Wallpaper['live'] },
  accent: string,
): string {
  const base = parseHex(w.color) ? w.color : '#0b0b10';
  const stops = w.gradient.filter((c) => parseHex(c));
  const acc = parseHex(accent) ? accent : '#7c5cff';
  switch (w.kind) {
    case 'color':
      return base;
    case 'gradient':
      if (stops.length === 0) return base;
      if (stops.length === 1) return stops[0];
      return `radial-gradient(80% 70% at 88% 8%, ${rgba(stops.at(-1)!, 0.45)}, transparent 70%), linear-gradient(${w.angle ?? 155}deg, ${stops.join(', ')})`;
    case 'live': {
      const [a, b, c] = stops.length >= 3 ? stops : [mixHex(base, '#000000', 0.2), mixHex(base, acc, 0.25), rotateHue(acc, -55)];
      return [
        `radial-gradient(55% 60% at 22% 30%, ${rgba(c, 0.75)}, transparent 70%)`,
        `radial-gradient(50% 55% at 80% 72%, ${rgba(acc, 0.55)}, transparent 70%)`,
        `linear-gradient(160deg, ${a}, ${b})`,
      ].join(', ');
    }
    case 'none':
      return `radial-gradient(60% 50% at 18% 12%, ${rgba(acc, 0.35)}, transparent 70%), linear-gradient(180deg, #101016, #060608)`;
    default:
      return `radial-gradient(70% 60% at 30% 30%, ${rgba(acc, 0.5)}, transparent 70%), linear-gradient(160deg, ${mixHex(base, acc, 0.15)}, #060608)`;
  }
}
