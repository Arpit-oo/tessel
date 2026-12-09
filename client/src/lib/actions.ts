/**
 * Card editor model: actions as the editor holds them (`ActionDraft`) and in their TOML/JSON shape
 * (crates/tessel-core/src/config.rs `Action`, which the snapshot also sends), hotkey chips, the
 * `add_tile` / `update_tile` payloads, and the size a new widget gets.
 */
import { canPlace, type Cell, type Placed } from './editgrid';
import type { Grid, TileStyle, WidgetKind } from './protocol';

export type Trigger = 'tap' | 'long' | 'double' | 'hold';
export const TRIGGERS: readonly Trigger[] = ['tap', 'long', 'double', 'hold'];

export const MEDIA_CMDS = ['play_pause', 'next', 'prev', 'vol_up', 'vol_down', 'mute'] as const;
export type MediaCmd = (typeof MEDIA_CMDS)[number];
export const POWER_CMDS = ['lock', 'sleep', 'restart', 'shutdown'] as const;
export type PowerCmd = (typeof POWER_CMDS)[number];
/** Power commands that may only sit on Hold (host validation does the same). */
const HOLD_ONLY: readonly PowerCmd[] = ['restart', 'shutdown'];

export type ActionDraft =
  | { kind: 'none' }
  | { kind: 'hotkey'; keys: string }
  | { kind: 'text'; text: string }
  | { kind: 'launch'; path: string; args: string[] }
  | { kind: 'url'; url: string }
  | { kind: 'media'; cmd: MediaCmd }
  | { kind: 'power'; cmd: PowerCmd }
  | { kind: 'folder'; id: string }
  | { kind: 'back' }
  | { kind: 'profile'; key: string }
  | { kind: 'open_screen'; screen: string }
  /** The lyrics screen (`{ open_screen = "lyrics" }` in the file). */
  | { kind: 'lyrics' }
  | { kind: 'timer'; minutes: number }
  /** Close the app in front on the PC (`"kill_active"`; Hold only). */
  | { kind: 'kill_active' }
  /** The task list on this device (`{ open_screen = "processes" }`): end any app from the deck. */
  | { kind: 'processes' }
  /** Shown, not edited (a sequence of steps): sent back exactly as it came. */
  | { kind: 'multi'; raw: unknown }
  /** A shape this editor doesn't know: kept as it was. */
  | { kind: 'other'; raw: unknown };

export type ActionKind = ActionDraft['kind'];
/** Kinds the editor can create (multi / other are only kept). */
export type EditableKind = Exclude<ActionKind, 'none' | 'multi' | 'other'>;

const EDITABLE: readonly EditableKind[] = [
  'hotkey', 'text', 'launch', 'url', 'media', 'power', 'profile', 'folder', 'back', 'open_screen', 'lyrics', 'timer',
  'kill_active', 'processes',
];

/** Action kinds a trigger can take (power is narrowed by `powerChoices`). */
export function kindsFor(_t: Trigger): EditableKind[] {
  return [...EDITABLE];
}

/** Power commands allowed on `t`: Restart and Shut down only on Hold. */
export function powerChoices(t: Trigger): PowerCmd[] {
  return POWER_CMDS.filter((c) => t === 'hold' || !HOLD_ONLY.includes(c));
}

/** A fresh action of `kind`, with sensible starting values. */
export function blankAction(kind: EditableKind | 'none', _t: Trigger): ActionDraft {
  switch (kind) {
    case 'hotkey': return { kind, keys: '' };
    case 'text': return { kind, text: '' };
    case 'launch': return { kind, path: '', args: [] };
    case 'url': return { kind, url: 'https://' };
    case 'media': return { kind, cmd: 'play_pause' };
    // Always Lock: a mis-tap on "Power" must never bind a forced shutdown.
    case 'power': return { kind, cmd: 'lock' };
    case 'folder': return { kind, id: '' };
    case 'back': return { kind };
    case 'profile': return { kind, key: '' };
    case 'open_screen': return { kind, screen: 'agents' };
    case 'lyrics': return { kind };
    case 'timer': return { kind, minutes: 5 };
    case 'kill_active': return { kind };
    case 'processes': return { kind };
    default: return { kind: 'none' };
  }
}

const isObj = (v: unknown): v is Record<string, unknown> => typeof v === 'object' && v != null && !Array.isArray(v);
const str = (v: unknown) => (typeof v === 'string' ? v : null);

/** TOML/JSON action (`{ hotkey = "ctrl+b" }`, `"back"`, ...) → draft. Absent → `none`. */
export function actionFromToml(v: unknown): ActionDraft {
  if (v == null) return { kind: 'none' };
  if (v === 'back') return { kind: 'back' };
  if (v === 'kill_active') return { kind: 'kill_active' };
  if (!isObj(v) || Object.keys(v).length !== 1) return { kind: 'other', raw: v };
  const [k, x] = Object.entries(v)[0];
  switch (k) {
    case 'hotkey': if (str(x) != null) return { kind: 'hotkey', keys: x as string }; break;
    case 'text': if (str(x) != null) return { kind: 'text', text: x as string }; break;
    case 'url': if (str(x) != null) return { kind: 'url', url: x as string }; break;
    case 'folder': if (str(x) != null) return { kind: 'folder', id: x as string }; break;
    case 'profile': if (str(x) != null) return { kind: 'profile', key: x as string }; break;
    case 'open_screen':
      if (x === 'lyrics') return { kind: 'lyrics' };
      if (x === 'processes') return { kind: 'processes' };
      if (str(x) != null) return { kind: 'open_screen', screen: x as string };
      break;
    case 'media':
      if (MEDIA_CMDS.includes(x as MediaCmd)) return { kind: 'media', cmd: x as MediaCmd };
      break;
    case 'power':
      if (POWER_CMDS.includes(x as PowerCmd)) return { kind: 'power', cmd: x as PowerCmd };
      break;
    case 'launch':
      if (isObj(x) && str(x.path) != null) {
        const args = Array.isArray(x.args) ? x.args.filter((a): a is string => typeof a === 'string') : [];
        return { kind: 'launch', path: x.path as string, args };
      }
      break;
    case 'timer':
      if (isObj(x) && typeof x.minutes === 'number') return { kind: 'timer', minutes: x.minutes };
      break;
    case 'multi':
      return { kind: 'multi', raw: v };
  }
  return { kind: 'other', raw: v };
}

/** Draft → TOML/JSON action; `null` for none. */
export function actionToToml(a: ActionDraft): unknown {
  switch (a.kind) {
    case 'none': return null;
    case 'hotkey': return { hotkey: a.keys };
    case 'text': return { text: a.text };
    case 'launch': {
      const args = a.args.filter((x) => x !== '');
      return { launch: args.length ? { path: a.path.trim(), args } : { path: a.path.trim() } };
    }
    case 'url': return { url: a.url.trim() };
    case 'media': return { media: a.cmd };
    case 'power': return { power: a.cmd };
    case 'folder': return { folder: a.id.trim() };
    case 'back': return 'back';
    case 'profile': return { profile: a.key };
    case 'open_screen': return { open_screen: a.screen };
    case 'lyrics': return { open_screen: 'lyrics' };
    case 'timer': return { timer: { minutes: a.minutes } };
    case 'kill_active': return 'kill_active';
    case 'processes': return { open_screen: 'processes' };
    case 'multi':
    case 'other': return a.raw;
  }
}

// ── Hotkeys ──────────────────────────────────────────────────────────────────

export const MODIFIERS = ['ctrl', 'alt', 'shift', 'win'] as const;
export type Modifier = (typeof MODIFIERS)[number];
const ALIAS: Record<string, string> = {
  control: 'ctrl', windows: 'win', meta: 'win', super: 'win', cmd: 'win', os: 'win',
  return: 'enter', escape: 'esc', del: 'delete', ins: 'insert', pgup: 'pageup', pgdn: 'pagedown',
  arrowup: 'up', arrowdown: 'down', arrowleft: 'left', arrowright: 'right', prtsc: 'printscreen',
};
const norm = (k: string) => { const l = k.trim().toLowerCase(); return ALIAS[l] ?? l; };
export const isModifier = (k: string) => (MODIFIERS as readonly string[]).includes(norm(k));

/** Chips → `"ctrl+shift+b"`: modifiers in the order ctrl, alt, shift, win, then the keys. */
export function hotkeyString(chips: readonly string[]): string {
  const keys = [...new Set(chips.map(norm).filter(Boolean))];
  const mods = MODIFIERS.filter((m) => keys.includes(m));
  return [...mods, ...keys.filter((k) => !isModifier(k))].join('+');
}

/** `"Ctrl+Shift+B"` → `["ctrl", "shift", "b"]`. */
export function hotkeyChips(s: string): string[] {
  return s.split('+').map(norm).filter(Boolean);
}

/** A keyboard event's key as a hotkey chip (`null` for keys the host can't send). */
export function chipFromKey(e: Pick<KeyboardEvent, 'key' | 'code'>): string | null {
  if (e.key === 'Control') return 'ctrl';
  if (e.key === 'Alt') return 'alt';
  if (e.key === 'Shift') return 'shift';
  if (e.key === 'Meta' || e.key === 'OS') return 'win';
  if (e.key === ' ') return 'space';
  if (e.key === '+') return 'plus';
  // Letters and digits by physical key, so Shift+1 records "1", not "!".
  const m = /^(?:Key([A-Z])|Digit(\d))$/.exec(e.code);
  if (m) return (m[1] ?? m[2]).toLowerCase();
  const k = norm(e.key);
  if (/^f([1-9]|1\d|2[0-4])$/.test(k)) return k;
  if (k.length === 1 && /[!-~]/.test(k)) return k;
  return NAMED_KEYS.includes(k) ? k : null;
}

/** Named keys the host understands (crates/tessel-host/src/actions/input.rs). */
export const NAMED_KEYS = [
  'enter', 'esc', 'tab', 'space', 'backspace', 'delete', 'insert', 'home', 'end', 'pageup', 'pagedown',
  'up', 'down', 'left', 'right', 'capslock', 'printscreen', 'plus',
];

// ── Validation ───────────────────────────────────────────────────────────────

/** Why `a` can't be saved on trigger `t`, or `null`. */
export function actionError(t: Trigger, a: ActionDraft): string | null {
  switch (a.kind) {
    case 'hotkey':
      return hotkeyChips(a.keys).some((k) => !isModifier(k)) ? null : 'Pick the key to press (not just Ctrl, Alt, Shift or Win).';
    case 'text': return a.text === '' ? 'Type the text to send.' : null;
    case 'launch': return a.path.trim() === '' ? 'Enter the app to launch (path or name).' : null;
    case 'url': return /^[a-z][a-z0-9+.-]*:\S+$/i.test(a.url.trim()) ? null : 'Enter the full address, e.g. https://example.com.';
    case 'power':
      return t !== 'hold' && HOLD_ONLY.includes(a.cmd) ? 'Restart and Shut down only work on Hold, so they never fire by accident.' : null;
    case 'folder': return a.id.trim() === '' ? 'Enter the folder id.' : null;
    case 'profile': return a.key === '' ? 'Pick a page.' : null;
    case 'timer': return Number.isInteger(a.minutes) && a.minutes >= 1 ? null : 'A timer needs at least 1 minute.';
    case 'kill_active': return t !== 'hold' ? 'Close app only works on Hold, so a stray tap never ends your work.' : null;
    default: return null;
  }
}

// ── Card payloads ────────────────────────────────────────────────────────────

/** What the editor edits. */
export interface CardDraft {
  label: string;
  icon: string | null;
  style: TileStyle;
  on: Record<Trigger, ActionDraft>;
  widget: WidgetKind | null;
}

/** A card as it is now (snapshot `TileView` fields). */
export interface CardOrig {
  label: string | null;
  icon: string | null;
  style: TileStyle | null;
  on: Record<string, unknown> | null;
  widget: WidgetKind | null;
}

export const EMPTY_STYLE: TileStyle = { bg: null, fg: null, image: null, glass: null, accent: null };

export function draftOf(o: CardOrig | null): CardDraft {
  const on = o?.on ?? {};
  return {
    label: o?.label ?? '',
    icon: o?.icon ?? null,
    style: { ...EMPTY_STYLE, ...(o?.style ?? {}) },
    on: { tap: actionFromToml(on.tap), long: actionFromToml(on.long), double: actionFromToml(on.double), hold: actionFromToml(on.hold) },
    widget: o?.widget ? { ...o.widget } : null,
  };
}

/** Deep equality for plain JSON values (key order ignored). */
function same(a: unknown, b: unknown): boolean {
  if (a === b) return true;
  if (Array.isArray(a) && Array.isArray(b)) return a.length === b.length && a.every((x, i) => same(x, b[i]));
  if (isObj(a) && isObj(b)) {
    const ka = Object.keys(a);
    return ka.length === Object.keys(b).length && ka.every((k) => k in b && same(a[k], b[k]));
  }
  return false;
}

/** The set keys of a style, or `null` when none are set. */
function styleValue(s: TileStyle | null): Record<string, unknown> | null {
  if (!s) return null;
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(s)) if (v != null && v !== '') out[k] = v;
  return Object.keys(out).length ? out : null;
}

function triggersValue(on: Partial<Record<Trigger, ActionDraft>>): Record<string, unknown> | null {
  const out: Record<string, unknown> = {};
  for (const t of TRIGGERS) {
    const v = on[t] ? actionToToml(on[t]) : null;
    if (v != null) out[t] = v;
  }
  return Object.keys(out).length ? out : null;
}

/**
 * The `on` patch value: `undefined` when the actions are unchanged (so the file keeps its
 * comments), `null` to remove them all, else every trigger that is set (the host replaces `on`).
 */
export function onPatch(orig: Record<string, unknown> | null, drafts: Record<Trigger, ActionDraft>): Record<string, unknown> | null | undefined {
  const o = orig ?? {};
  const before = triggersValue({ tap: actionFromToml(o.tap), long: actionFromToml(o.long), double: actionFromToml(o.double), hold: actionFromToml(o.hold) });
  const after = triggersValue(drafts);
  return same(before, after) ? undefined : after;
}

const text = (s: string | null) => (s == null || s.trim() === '' ? null : s.trim());

/**
 * `add_tile` tile (orig `null`) or `update_tile` patch: only fields that changed; `null` removes a
 * key. `{}` = nothing to save.
 */
export function tilePatch(orig: CardOrig | null, d: CardDraft): Record<string, unknown> {
  const next = {
    label: text(d.label),
    icon: text(d.icon),
    style: styleValue(d.style),
    widget: d.widget,
  };
  const out: Record<string, unknown> = {};
  if (!orig) {
    for (const [k, v] of Object.entries(next)) if (v != null) out[k] = v;
    const on = triggersValue(d.on);
    if (on) out.on = on;
    return out;
  }
  const prev = { label: orig.label ?? null, icon: orig.icon ?? null, style: styleValue(orig.style), widget: orig.widget ?? null };
  for (const k of Object.keys(next) as (keyof typeof next)[]) if (!same(prev[k], next[k])) out[k] = next[k];
  const on = onPatch(orig.on, d.on);
  if (on !== undefined) out.on = on;
  return out;
}

/** First error among the card's actions, with its trigger. */
export function draftError(d: CardDraft): string | null {
  for (const t of TRIGGERS) {
    const e = actionError(t, d.on[t]);
    if (e) return `${TRIGGER_LABEL[t]}: ${e}`;
  }
  return null;
}

// ── Widgets ──────────────────────────────────────────────────────────────────

export type WidgetName = WidgetKind['kind'];

export const WIDGET_DEFAULTS: Record<WidgetName, WidgetKind> = {
  clock: { kind: 'clock', style: 'dot_matrix', seconds: false, h24: true, date: false },
  now_playing: { kind: 'now_playing' },
  visualizer: { kind: 'visualizer', style: 'bars', color: 'accent', caps: true },
  volume: { kind: 'volume' },
  gauge: { kind: 'gauge', metric: 'cpu' },
  timer: { kind: 'timer', minutes: 25, mode: 'countdown' },
  lyrics: { kind: 'lyrics' },
  life_weeks: { kind: 'life_weeks', birth: '2000-01-01', years: 90 },
};

const PREFERRED_SPAN: Record<WidgetName, Cell> = {
  clock: [2, 1],
  now_playing: [2, 1],
  visualizer: [2, 1],
  volume: [1, 1],
  gauge: [1, 1],
  timer: [1, 1],
  lyrics: [2, 2],
  life_weeks: [2, 2],
};

/** Span for a new widget at `pos`: its natural size if free, else one cell. */
export function widgetSpan(kind: WidgetName, pos: Cell, tiles: Placed[], grid: Grid): Cell {
  const want = PREFERRED_SPAN[kind];
  return canPlace(tiles, '\u0000new', pos, want, grid) === 'ok' ? [...want] : [1, 1];
}

// ── Labels ───────────────────────────────────────────────────────────────────

export const TRIGGER_LABEL: Record<Trigger, string> = { tap: 'Tap', long: 'Long press', double: 'Double tap', hold: 'Hold' };

export const ACTION_LABEL: Record<ActionKind, string> = {
  none: 'Nothing',
  hotkey: 'Hotkey',
  text: 'Type text',
  launch: 'Launch app',
  url: 'Open URL',
  media: 'Media',
  power: 'Power',
  folder: 'Open folder',
  back: 'Go back',
  profile: 'Go to page',
  open_screen: 'Open screen',
  lyrics: 'Show lyrics',
  timer: 'Timer',
  kill_active: 'Close app in front',
  processes: 'Task list',
  multi: 'Sequence',
  other: 'Custom',
};

export const MEDIA_LABEL: Record<MediaCmd, string> = {
  play_pause: 'Play / pause', next: 'Next', prev: 'Previous', vol_up: 'Volume up', vol_down: 'Volume down', mute: 'Mute',
};
export const POWER_LABEL: Record<PowerCmd, string> = { lock: 'Lock', sleep: 'Sleep', restart: 'Restart', shutdown: 'Shut down' };
