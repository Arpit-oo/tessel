import { describe, expect, it } from 'vitest';
import { explainTile, prettyKeys } from './describe';
import type { TileView } from './protocol';

const tile = (on: Record<string, unknown>, extra: Partial<TileView> = {}): TileView => ({
  id: 't', pos: [0, 0], span: [1, 1], key: null, label: 'Card', icon: null, style: null, widget: null,
  has: { tap: 'tap' in on, long: 'long' in on, double: 'double' in on, hold: 'hold' in on },
  on, folder: false, ...extra,
});

const vscode = (...steps: unknown[]) => ({
  multi: [{ action: { focus: { app: 'Code.exe', path: 'C:/x/Code.exe' } } }, ...steps.map((action) => ({ action }))],
});

describe('explainTile', () => {
  it('names well-known VS Code shortcuts and says it brings VS Code forward', () => {
    const e = explainTile(tile({ tap: vscode({ hotkey: 'ctrl+shift+g' }) }, { label: 'Git' }))!;
    expect(e.title).toBe('Git');
    expect(e.lines[0]).toEqual({ how: 'Tap', what: 'Opens Source Control (Git changes, commit)', keys: 'Ctrl + Shift + G' });
    expect(e.note).toContain('VS Code');
  });

  it('reads a key chord as one shortcut (Zen mode = Ctrl+K, then Z)', () => {
    const e = explainTile(tile({ tap: vscode({ hotkey: 'ctrl+k' }, { hotkey: 'z' }) }))!;
    expect(e.lines[0].what).toMatch(/^Zen mode/);
    expect(e.lines[0].keys).toBe('Ctrl + K, then Z');
  });

  it('matches shortcuts however their modifiers are ordered', () => {
    const e = explainTile(tile({ tap: vscode({ hotkey: 'shift+alt+f' }) }))!;
    expect(e.lines[0].what).toBe('Formats the current file');
  });

  it('falls back to the keys for an unknown shortcut', () => {
    expect(explainTile(tile({ tap: { hotkey: 'ctrl+alt+q' } }))!.lines[0].what).toBe('Presses Ctrl + Alt + Q');
  });

  it('describes every trigger a card has', () => {
    const e = explainTile(tile({ tap: { hotkey: 'f5' }, long: { hotkey: 'shift+f5' } }))!;
    expect(e.lines.map((l) => l.how)).toEqual(['Tap', 'Long-press']);
  });

  it('covers apps, links, media, power, pages and closing apps', () => {
    const what = (on: unknown) => explainTile(tile({ tap: on }))!.lines[0].what;
    expect(what({ launch: { path: 'C:/Program Files/VideoLAN/VLC/vlc.exe' } })).toBe('Opens vlc');
    expect(what({ launch: { path: 'C:/u/WindowsApps/wt.exe', args: ['new-tab', 'claude'] } })).toBe('Opens a terminal running Claude Code');
    expect(what({ url: 'https://www.youtube.com' })).toBe('Opens youtube.com in your browser');
    expect(what({ media: 'play_pause' })).toBe('Plays or pauses the music');
    expect(what({ power: 'lock' })).toBe('Locks the PC');
    expect(what({ profile: 'coding' })).toBe('Goes to the coding page');
    expect(what({ open_screen: 'processes' })).toMatch(/running apps/);
    expect(explainTile(tile({ hold: 'kill_active' }))!.lines[0]).toEqual({ how: 'Hold', what: 'Closes the app in front on the PC', keys: undefined });
  });

  it('explains widget cards', () => {
    const e = explainTile(tile({}, { label: null, widget: { kind: 'gauge', metric: 'cpu' } as TileView['widget'] }))!;
    expect(e.title).toBe('gauge');
    expect(e.lines[0].what).toMatch(/Live PC usage/);
  });

  it('has nothing to say for an empty card', () => {
    expect(explainTile(tile({}))).toBeNull();
  });
});

describe('prettyKeys', () => {
  it('capitalises keys for display', () => {
    expect(prettyKeys('ctrl+shift+escape')).toBe('Ctrl + Shift + Esc');
    expect(prettyKeys('win+e')).toBe('Win + E');
  });
});
