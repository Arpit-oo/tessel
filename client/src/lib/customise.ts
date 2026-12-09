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
import type { EditOp, EditResult, Orientation, Overrides, Theme, Wallpaper } from './protocol';
import { mixHex, parseHex, patternInk, rotateHue } from './theme';
import { isPattern, patternPaint } from '../wallpapers/pattern';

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

export type WallField = 'kind' | 'live' | 'album_look' | 'color' | 'gradient' | 'angle' | 'image' | 'dim' | 'blur' | 'saturation' | 'parallax';

/** One wallpaper key as the host stores it. Choosing a colour, gradient, photo or live style switches `kind` with it. */
export function wallpaperPatch<K extends WallField>(field: K, value: Wallpaper[K]): Patch {
  switch (field) {
    case 'color': return { kind: 'color', color: String(value).toLowerCase() };
    case 'gradient': return { kind: 'gradient', gradient: (value as string[]).map((c) => c.toLowerCase()) };
    case 'image': return { kind: 'image', image: value };
    case 'live': return { kind: 'live', live: value };
    case 'album_look': return { kind: 'album_art', album_look: value };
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

/** The look a preset tap brings: the host also drops that scope's wallpaper table, so the
 * preset's default wallpaper shows (with the resolved defaults for keys it doesn't set). */
function presetWallpaper(name: string): Partial<Wallpaper> {
  const w = presetByName(name)?.wallpaper;
  if (!w) return {};
  return { ...w, angle: 155, blur: 0, saturation: 1, parallax: true };
}

/** Which more specific layer hides a change's key here, so it won't show on this device. */
export type Shadow = 'device' | 'page' | null;

/**
 * `key` of a change at `scope` is hidden on this device (orientation `side`) by its own layer or
 * this page's: an "All devices" theme key this device sets; an "All devices" wallpaper key the
 * device (or its preset) or the page sets; a "This device" wallpaper key the page sets.
 */
export function shadowOf(
  ov: Overrides,
  at: { kind: 'theme'; scope: ThemeScope } | { kind: 'wallpaper'; scope: WallScope },
  key: string,
  side: Orientation,
): Shadow {
  if (at.kind === 'theme') return at.scope === 'global' && ov.theme.includes(key) ? 'device' : null;
  if (at.scope === 'global' && ov.device_wallpaper[side].includes(key)) return 'device';
  if (at.scope !== 'page' && ov.page_wallpaper[side].includes(key)) return 'page';
  return null;
}

export const SHADOW_NOTE: Record<'device' | 'page', string> = {
  device: 'This device overrides this — switch to This device to change it here',
  page: 'This page overrides this — switch to This page to change it here',
};

function changeOp(c: LookChange): EditOp {
  return c.kind === 'theme' ? themeOp(c.scope, c.patch, c.preset) : wallpaperOp(c.target, c.patch);
}

/** Changes with the same key go to the same table, so they can merge into one op. */
function changeKey(c: LookChange): string {
  if (c.kind === 'theme') return `theme:${c.scope}`;
  const t = c.target;
  return `wall:${t.scope}:${t.orientation}:${t.scope === 'page' ? t.profile : ''}`;
}

/** A key of `c` that won't show on this device (a more specific layer sets it): not previewed. */
export type Hidden = (at: { kind: 'theme'; scope: ThemeScope } | { kind: 'wallpaper'; scope: WallScope }, key: string, side: Orientation) => boolean;

const SIDES: Orientation[] = ['landscape', 'portrait'];

function assignVisible(into: Record<string, unknown>, from: Record<string, unknown>, keep: (k: string) => boolean) {
  for (const [k, v] of Object.entries(from)) if (keep(k)) into[k] = v;
}

function layOver(o: LookOverlay, c: LookChange, hidden: Hidden) {
  if (c.kind === 'theme') {
    const at = { kind: 'theme' as const, scope: c.scope };
    const keep = (k: string) => !hidden(at, k, 'landscape');
    if (c.preset) {
      assignVisible(o.theme, { ...(presetByName(c.preset)?.theme ?? {}) }, keep);
      const wat = { kind: 'wallpaper' as const, scope: c.scope };
      for (const s of SIDES) assignVisible(o.wallpaper[s], presetWallpaper(c.preset), (k) => !hidden(wat, k, s));
    }
    assignVisible(o.theme, c.patch, keep);
    return;
  }
  const at = { kind: 'wallpaper' as const, scope: c.target.scope };
  const sides = c.target.orientation === 'both' ? SIDES : [c.target.orientation];
  for (const s of sides) assignVisible(o.wallpaper[s], c.patch, (k) => !hidden(at, k, s));
}

interface Entry {
  key: string;
  change: LookChange;
  /** queued → sent → saved (waiting for its snapshot) → gone. */
  state: 'queued' | 'sent' | 'saved';
  rev?: number;
  /** Every push merged into this entry: told the op's answer (null if it never went out). */
  waiters: ((r: EditResult | null) => void)[];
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
    /** Keys a more specific layer sets: saved, but not previewed (they'd snap back). */
    hidden?: Hidden;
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

  /**
   * Save `change` (after the debounce), previewing it until its snapshot is in. Resolves with the
   * answer to the op that carried it (merged changes share one), or `null` if it never went out.
   */
  push(change: LookChange): Promise<EditResult | null> {
    this.#transient = null;
    const key = changeKey(change);
    const last = this.#entries.at(-1);
    let entry: Entry;
    if (last && last.state === 'queued' && last.key === key) {
      if (change.kind === 'theme' && change.preset) last.change = { ...change, patch: { ...change.patch } };
      else last.change = { ...last.change, patch: { ...last.change.patch, ...change.patch } } as LookChange;
      entry = last;
    } else {
      entry = { key, change: { ...change, patch: { ...change.patch } } as LookChange, state: 'queued', waiters: [] };
      this.#entries.push(entry);
    }
    const done = new Promise<EditResult | null>((r) => entry.waiters.push(r));
    this.#due = false;
    if (this.#timer) clearTimeout(this.#timer);
    this.#timer = setTimeout(() => {
      this.#timer = null;
      this.#due = true;
      this.#pump();
    }, this.o.delayMs ?? SAVE_DELAY_MS);
    this.onchange?.();
    return done;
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
    const hidden = this.o.hidden ?? (() => false);
    for (const e of this.#entries) layOver(o, e.change, hidden);
    if (this.#transient) layOver(o, this.#transient, hidden);
    return o;
  }

  dispose() {
    if (this.#timer) clearTimeout(this.#timer);
    if (this.#retry) clearTimeout(this.#retry);
    this.#timer = this.#retry = null;
    for (const e of this.#entries) if (e.state === 'queued') this.#settle(e, null);
  }

  #settle(e: Entry, r: EditResult | null) {
    const w = e.waiters;
    e.waiters = [];
    for (const f of w) f(r);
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
      this.#settle(e, r);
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
      this.#settle(e, r);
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
  /** Pattern wallpapers (drip, sparkle) are drawn in px: shrink them for small previews. */
  scale = 0.3,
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
      if (isPattern(w.live)) return patternPaint(w.live, base, patternInk(w), scale);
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

// ── "Preset applied — Undo" ──

/**
 * The Undo offer after a preset tap. It appears only once that preset's own op succeeded, and
 * may undo only while that op is still the latest edit: the config revision is still the one
 * the preset produced (any later edit — this device's card move, another device's change — moves
 * it on). Anything else (refused, superseded by another change, sheet closed) withdraws it.
 */
export class PresetUndo {
  #seq = 0;
  #at: { label: string; rev: number } | null = null;
  onchange: (() => void) | null = null;

  constructor(private o: { rev: () => number; undo: () => Promise<EditResult> }) {}

  /** The preset label on offer, or null. */
  get shown(): string | null {
    return this.#at?.label ?? null;
  }

  get canUndo(): boolean {
    return this.#at != null && this.o.rev() === this.#at.rev;
  }

  /** A preset `label` was tapped; `result` is its op's answer (LookSaver.push). */
  async applied(label: string, result: Promise<EditResult | null>) {
    const seq = ++this.#seq;
    if (this.#at) this.#set(null);
    const r = await result;
    if (seq !== this.#seq || !r?.ok || r.rev == null) return;
    this.#set({ label, rev: r.rev });
  }

  /** Withdraw the offer (another change, the sheet closed, dismissed). */
  drop() {
    this.#seq++;
    this.#set(null);
  }

  /** A snapshot or result at revision `rev` arrived: a later edit ends the offer. */
  seen(rev: number) {
    if (this.#at && rev > this.#at.rev) this.drop();
  }

  /** Undo the preset if it's still the latest edit; `null` (offer withdrawn) if not. */
  async undo(): Promise<EditResult | null> {
    if (!this.canUndo) {
      this.drop();
      return null;
    }
    this.#seq++;
    const r = await this.o.undo();
    this.#set(null);
    return r;
  }

  #set(v: { label: string; rev: number } | null) {
    this.#at = v;
    this.onchange?.();
  }
}
