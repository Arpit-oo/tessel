import { describe, expect, it } from 'vitest';
import {
  actionError,
  actionFromToml,
  actionToToml,
  blankAction,
  hotkeyChips,
  hotkeyString,
  kindsFor,
  onPatch,
  powerChoices,
  tilePatch,
  widgetSpan,
  type ActionDraft,
  type CardDraft,
} from './actions';

describe('actions', () => {
  it('action_roundtrip_all_kinds', () => {
    // Every Action shape from crates/tessel-core/src/config.rs, as the snapshot / TOML carries it.
    const all: unknown[] = [
      { hotkey: 'ctrl+shift+b' },
      { text: 'Hello, world' },
      { launch: { path: 'C:/Program Files/OBS/obs64.exe', args: ['--startreplaybuffer', '--minimize-to-tray'] } },
      { launch: { path: 'notepad.exe' } },
      { url: 'https://example.com' },
      { media: 'play_pause' },
      { media: 'vol_down' },
      { power: 'lock' },
      { power: 'shutdown' },
      { multi: [{ action: { hotkey: 'ctrl+c' }, delay_ms: 0 }, { action: { text: 'x' }, delay_ms: 50 }] },
      { folder: 'apps' },
      'back',
      { profile: 'stream' },
      { open_screen: 'agents' },
      { open_screen: 'lyrics' },
      { timer: { minutes: 25 } },
    ];
    for (const v of all) expect(actionToToml(actionFromToml(v))).toEqual(v);
    // The snapshot sends `args: []` for a launch without arguments; it comes back without them.
    expect(actionToToml(actionFromToml({ launch: { path: 'a.exe', args: [] } }))).toEqual({ launch: { path: 'a.exe' } });
    // Multi is shown, not edited: kept as it was.
    expect(actionFromToml(all[9])).toMatchObject({ kind: 'multi' });
    // The lyrics screen is its own action in the editor.
    expect(actionFromToml({ open_screen: 'lyrics' })).toEqual({ kind: 'lyrics' });
    // Nothing bound.
    expect(actionFromToml(undefined)).toEqual({ kind: 'none' });
    expect(actionFromToml(null)).toEqual({ kind: 'none' });
    expect(actionToToml({ kind: 'none' })).toBeNull();
  });

  it('power_shutdown_only_on_hold', () => {
    expect(powerChoices('tap')).toEqual(['lock', 'sleep']);
    expect(powerChoices('long')).toEqual(['lock', 'sleep']);
    expect(powerChoices('double')).toEqual(['lock', 'sleep']);
    expect(powerChoices('hold')).toEqual(['lock', 'sleep', 'restart', 'shutdown']);
    const off: ActionDraft = { kind: 'power', cmd: 'shutdown' };
    expect(actionError('tap', off)).toMatch(/hold/i);
    expect(actionError('double', { kind: 'power', cmd: 'restart' })).toMatch(/hold/i);
    expect(actionError('hold', off)).toBeNull();
    expect(actionError('tap', { kind: 'power', cmd: 'lock' })).toBeNull();
    // Every trigger offers power (lock/sleep at least).
    for (const t of ['tap', 'long', 'double', 'hold'] as const) expect(kindsFor(t)).toContain('power');
  });

  it('power_defaults_to_lock_on_every_trigger', () => {
    // Picking "Power" (even on Hold) must not bind Shut down by default.
    for (const t of ['tap', 'long', 'double', 'hold'] as const) {
      expect(blankAction('power', t)).toEqual({ kind: 'power', cmd: 'lock' });
    }
  });

  it('hotkey_string_order', () => {
    expect(hotkeyString(['b', 'shift', 'ctrl'])).toBe('ctrl+shift+b');
    expect(hotkeyString(['win', 'shift', 'alt', 'ctrl', 'k'])).toBe('ctrl+alt+shift+win+k');
    expect(hotkeyString(['Shift', 'Control', 'F5'])).toBe('ctrl+shift+f5');
    expect(hotkeyString(['meta', 'd'])).toBe('win+d');
    expect(hotkeyString(['alt', 'alt', 'tab'])).toBe('alt+tab');
    expect(hotkeyChips('Ctrl+Shift+B')).toEqual(['ctrl', 'shift', 'b']);
    expect(hotkeyChips('')).toEqual([]);
  });

  it('action_errors_name_missing_fields', () => {
    expect(actionError('tap', { kind: 'hotkey', keys: '' })).toMatch(/key/i);
    expect(actionError('tap', { kind: 'hotkey', keys: 'ctrl+shift' })).toMatch(/key/i);
    expect(actionError('tap', { kind: 'hotkey', keys: 'ctrl+b' })).toBeNull();
    expect(actionError('tap', { kind: 'launch', path: ' ', args: [] })).toMatch(/app/i);
    expect(actionError('tap', { kind: 'url', url: '' })).toMatch(/address/i);
    expect(actionError('tap', { kind: 'timer', minutes: 0 })).toMatch(/minute/i);
  });

  it('on_patch_only_when_changed', () => {
    const orig = { tap: { hotkey: 'ctrl+b' }, hold: { power: 'shutdown' } };
    const same = { tap: actionFromToml(orig.tap), long: actionFromToml(undefined), double: actionFromToml(undefined), hold: actionFromToml(orig.hold) };
    expect(onPatch(orig, same)).toBeUndefined();
    const changed = { ...same, tap: { kind: 'text', text: 'hi' } as ActionDraft, hold: { kind: 'none' } as ActionDraft };
    expect(onPatch(orig, changed)).toEqual({ tap: { text: 'hi' } });
    const cleared = { tap: { kind: 'none' }, long: { kind: 'none' }, double: { kind: 'none' }, hold: { kind: 'none' } } as const;
    expect(onPatch(orig, cleared)).toBeNull();
  });

  it('tile_patch_sends_changed_fields', () => {
    const none = { kind: 'none' } as const;
    const base: CardDraft = {
      label: 'OBS',
      icon: 'video',
      style: { bg: null, fg: null, image: null, glass: null, accent: null },
      on: { tap: { kind: 'hotkey', keys: 'ctrl+shift+b' }, long: none, double: none, hold: none },
      widget: null,
    };
    const orig = { label: 'OBS', icon: 'video', style: null, on: { tap: { hotkey: 'ctrl+shift+b' } }, widget: null };
    expect(tilePatch(orig, base)).toEqual({});
    expect(tilePatch(orig, { ...base, label: '  ', style: { ...base.style, bg: '#112233', glass: false } })).toEqual({
      label: null,
      style: { bg: '#112233', glass: false },
    });
    expect(tilePatch(null, { ...base, widget: { kind: 'gauge', metric: 'gpu' } })).toEqual({
      label: 'OBS',
      icon: 'video',
      on: { tap: { hotkey: 'ctrl+shift+b' } },
      widget: { kind: 'gauge', metric: 'gpu' },
    });
    // A style emptied out goes away.
    expect(tilePatch({ ...orig, style: { bg: '#000', fg: null, image: null, glass: null, accent: null } }, base)).toEqual({ style: null });
  });

  it('widget_span_shrinks_to_fit', () => {
    const grid = { cols: 5, rows: 3 };
    expect(widgetSpan('clock', [0, 0], [], grid)).toEqual([2, 1]);
    expect(widgetSpan('volume', [0, 0], [], grid)).toEqual([1, 1]);
    // Last column: the 2-wide clock falls back to one cell.
    expect(widgetSpan('clock', [4, 0], [], grid)).toEqual([1, 1]);
    // Neighbour in the way.
    expect(widgetSpan('now_playing', [0, 0], [{ id: 'x', pos: [1, 0], span: [1, 1] }], grid)).toEqual([1, 1]);
  });
});
