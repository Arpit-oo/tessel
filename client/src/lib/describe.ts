/**
 * Plain-English descriptions of what a deck card does, shown when the card is held
 * ("hold to explain"). Built from the card's actions in their TOML shape, so it works for any card
 * the user makes, with friendlier wording for well-known shortcuts.
 */
import { actionFromToml, hotkeyChips, hotkeyString, type ActionDraft } from './actions';
import type { TileView } from './protocol';

export interface Explain {
  title: string;
  /** One line per trigger: `{ how: "Tap", what: "Opens Source Control" }`. */
  lines: { how: string; what: string; keys?: string }[];
  /** A note under the lines (e.g. "Works in VS Code; opens it if it's closed."). */
  note?: string;
}

const HOW: Record<string, string> = { tap: 'Tap', double: 'Double-tap', long: 'Long-press', hold: 'Hold' };

/** Canonical form (`"alt+shift+f"`), so the tables below match however a shortcut is written. */
const canon = (s: string) => hotkeyString(hotkeyChips(s));

const WINDOWS_KEYS: Record<string, string> = {
  'win+e': 'Opens File Explorer',
  'shift+win+s': 'Takes a screenshot of part of the screen',
  'win+v': 'Opens clipboard history',
  'win+tab': 'Opens Task View (all your windows)',
  'win+d': 'Shows the desktop',
  'win+n': 'Opens notifications',
  'win+a': 'Opens quick settings',
  'win+i': 'Opens Windows Settings',
  'win+l': 'Locks the PC',
  'win+.': 'Opens the emoji picker',
  'ctrl+win+left': 'Switches to the virtual desktop on the left',
  'ctrl+win+right': 'Switches to the virtual desktop on the right',
  'ctrl+shift+escape': 'Opens Task Manager',
  'ctrl+shift+m': 'Mutes your mic in Discord',
  'ctrl+shift+d': 'Deafens you in Discord',
  'alt+f4': 'Closes the window in front',
  'ctrl+c': 'Copies',
  'ctrl+v': 'Pastes',
  'ctrl+z': 'Undoes',
};

const APP_KEYS: Record<string, Record<string, string>> = {
  'code.exe': {
    'ctrl+shift+p': 'Opens the Command Palette (run any command)',
    'ctrl+p': 'Jumps to a file by name',
    'ctrl+`': 'Shows or hides the terminal panel',
    'f5': 'Starts debugging (runs your app)',
    'shift+f5': 'Stops debugging',
    'ctrl+shift+b': 'Runs the build task',
    'ctrl+shift+f': 'Searches across all files',
    'ctrl+shift+g': 'Opens Source Control (Git changes, commit)',
    'alt+shift+f': 'Formats the current file',
    'ctrl+\\': 'Splits the editor into two side by side',
    'ctrl+b': 'Shows or hides the sidebar',
    'ctrl+k s': 'Saves every open file',
    'ctrl+k z': 'Zen mode: full screen, code only. Press Esc twice to leave',
  },
};

const APP_NAMES: Record<string, string> = { 'code.exe': 'VS Code' };

/** `"ctrl+shift+g"` → `"Ctrl + Shift + G"`. */
export function prettyKeys(s: string): string {
  return hotkeyChips(s)
    .map((k) => (k === 'win' ? 'Win' : k === 'esc' ? 'Esc' : k.length === 1 ? k.toUpperCase() : k[0].toUpperCase() + k.slice(1)))
    .join(' + ');
}

const appName = (exe: string) => APP_NAMES[exe.toLowerCase()] ?? exe.replace(/\.exe$/i, '');
const fileName = (path: string) => (path.split(/[\\/]/).pop() ?? path).replace(/\.exe$/i, '');

function keysMeaning(keys: string, app: string | null): string | null {
  const own = app ? APP_KEYS[app.toLowerCase()]?.[keys] : undefined;
  return own ?? WINDOWS_KEYS[keys] ?? null;
}

function urlWhat(u: string): string {
  if (/^steam:/i.test(u)) return 'Opens Steam';
  try {
    const host = new URL(u).hostname.replace(/^www\./, '');
    return host ? `Opens ${host} in your browser` : `Opens ${u}`;
  } catch {
    return `Opens ${u}`;
  }
}

const MEDIA: Record<string, string> = {
  play_pause: 'Plays or pauses the music', next: 'Skips to the next track', prev: 'Goes back a track',
  vol_up: 'Turns the PC volume up', vol_down: 'Turns the PC volume down', mute: 'Mutes or unmutes the PC',
};
const POWER: Record<string, string> = {
  lock: 'Locks the PC', sleep: 'Puts the PC to sleep', restart: 'Restarts the PC', shutdown: 'Shuts the PC down',
};
const SCREENS: Record<string, string> = {
  agents: 'Opens Claude agents (approve or deny requests)', lyrics: 'Opens live lyrics', processes: 'Shows running apps; end any of them',
};

/** What one action does, and the keys it presses (if any). */
function actionWhat(d: ActionDraft, app: string | null): { what: string; keys?: string } {
  switch (d.kind) {
    case 'hotkey': {
      const k = canon(d.keys);
      return { what: keysMeaning(k, app) ?? `Presses ${prettyKeys(d.keys)}`, keys: prettyKeys(d.keys) };
    }
    case 'text': return { what: `Types “${d.text.length > 40 ? `${d.text.slice(0, 40)}…` : d.text}”` };
    case 'launch': {
      const name = fileName(d.path);
      if (/^wt$/i.test(name) && d.args.includes('claude')) return { what: 'Opens a terminal running Claude Code' };
      if (/^wt$/i.test(name)) return { what: 'Opens Windows Terminal' };
      if (/^update$/i.test(name) && d.args[1]) return { what: `Opens ${fileName(d.args[1])}` };
      return { what: `Opens ${name}` };
    }
    case 'url': return { what: urlWhat(d.url) };
    case 'media': return { what: MEDIA[d.cmd] ?? d.cmd };
    case 'power': return { what: POWER[d.cmd] ?? d.cmd };
    case 'profile': return { what: `Goes to the ${d.key} page` };
    case 'folder': return { what: 'Opens this folder of cards' };
    case 'back': return { what: 'Goes back' };
    case 'open_screen': return { what: SCREENS[d.screen] ?? `Opens ${d.screen}` };
    case 'lyrics': return { what: SCREENS.lyrics };
    case 'processes': return { what: SCREENS.processes };
    case 'timer': return { what: `Starts a ${d.minutes}-minute timer` };
    case 'kill_active': return { what: 'Closes the app in front on the PC' };
    case 'multi': return multiWhat(d.raw, app);
    case 'other': return otherWhat(d.raw);
    case 'none': return { what: '' };
  }
}

function otherWhat(raw: unknown): { what: string } {
  const f = (raw as { focus?: { app?: unknown } })?.focus;
  if (f && typeof f.app === 'string') return { what: `Brings ${appName(f.app)} to the front` };
  return { what: 'Runs a custom action' };
}

/** The app a `multi` focuses first (`{ focus = { app = "Code.exe" } }`), if any. */
export function focusApp(raw: unknown): string | null {
  const steps = (raw as { multi?: { action?: unknown }[] })?.multi;
  const first = Array.isArray(steps) ? (steps[0]?.action as { focus?: { app?: unknown } } | undefined) : undefined;
  return typeof first?.focus?.app === 'string' ? first.focus.app : null;
}

function multiWhat(raw: unknown, app: string | null): { what: string; keys?: string } {
  const steps = ((raw as { multi?: { action?: unknown }[] })?.multi ?? []).map((s) => s?.action);
  const ctx = focusApp(raw) ?? app;
  const rest = steps.filter((a) => !(a && typeof a === 'object' && 'focus' in a)).map(actionFromToml);
  // A key chord (Ctrl+K, then Z): look the whole sequence up.
  if (rest.length > 0 && rest.every((d) => d.kind === 'hotkey')) {
    const chord = rest.map((d) => canon((d as { keys: string }).keys)).join(' ');
    const keys = rest.map((d) => prettyKeys((d as { keys: string }).keys)).join(', then ');
    const known = keysMeaning(chord, ctx);
    if (known) return { what: known, keys };
    if (rest.length === 1) return actionWhat(rest[0], ctx);
    return { what: `Presses ${keys}`, keys };
  }
  if (rest.length === 1) return actionWhat(rest[0], ctx);
  const parts = rest.map((d) => actionWhat(d, ctx).what).filter(Boolean);
  return { what: parts.length ? parts.join(', then ') : 'Runs several steps' };
}

const WIDGETS: Record<string, string> = {
  now_playing: 'What’s playing on the PC. Use its buttons to control the music',
  visualizer: 'Moves to the sound your PC is playing',
  clock: 'The time. Tap the small timer icon to switch to a timer',
  timer: 'Tap to start or pause. Long-press to reset. The chips set the length',
  gauge: 'Live PC usage. Tap it to see what’s using the most',
  volume: 'Drag to change the PC volume. Tap the speaker to mute',
  lyrics: 'Live lyrics for the song playing. Tap to go full screen',
  agents: 'Your Claude Code sessions. Requests to approve show up here',
  life_weeks: 'Your life in weeks: every dot is one week',
};

/** The explanation for a card; null when there's nothing to say. */
export function explainTile(t: TileView): Explain | null {
  const title = t.label ?? (t.widget ? t.widget.kind.replace(/_/g, ' ') : 'Card');
  const lines: Explain['lines'] = [];
  let ctx: string | null = null;
  for (const trig of ['tap', 'double', 'long', 'hold'] as const) {
    const raw = t.on?.[trig];
    if (raw == null) continue;
    ctx ??= focusApp(raw);
    const { what, keys } = actionWhat(actionFromToml(raw), null);
    if (what) lines.push({ how: HOW[trig], what, keys });
  }
  if (t.widget && WIDGETS[t.widget.kind]) lines.push({ how: 'Card', what: WIDGETS[t.widget.kind] });
  if (lines.length === 0) return null;
  const note = ctx ? `Works in ${appName(ctx)}. Brings it to the front first, and opens it if it's closed.` : undefined;
  return { title, lines, note };
}
