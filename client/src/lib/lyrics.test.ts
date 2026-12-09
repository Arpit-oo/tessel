import { describe, expect, it } from 'vitest';
import { LyricsClock, lyricsView, plainLines, syncedFrom, trackKey, type LyricsMsg } from './lyrics';
import type { NowPlayingView } from './widgets';

// Invented placeholder lines only.
const LRC = '[00:01.00]paper lanterns drifting\n[00:04.50]counting tiles at noon\n[00:08.00]\n[00:10.20]a kettle hums in blue';

const np = (o: Partial<NowPlayingView> = {}): NowPlayingView => ({
  title: 'Tile Song', artist: 'The Grids', album: 'Mosaic', playing: true, posMs: 0, durMs: 200_400,
  at: 1000, artUrl: null, artHash: null, palette: null, ...o,
});
const KEY = 'The Grids\u001fTile Song\u001f200';
const msg = (o: Partial<LyricsMsg> = {}): LyricsMsg => ({ track_key: KEY, synced: LRC, plain: null, status: 'ok', ...o });

describe('trackKey', () => {
  it('matches the host: trimmed fields, seconds rounded half up', () => {
    expect(trackKey(np())).toBe(KEY);
    expect(trackKey(np({ artist: '  The Grids ', title: 'Tile Song ', durMs: 200_500 }))).toBe('The Grids\u001fTile Song\u001f201');
    expect(trackKey(np({ durMs: 200_499 }))).toBe(KEY);
    expect(trackKey(np({ title: null, artist: null, durMs: 0 }))).toBe('\u001f\u001f0');
    expect(trackKey(null)).toBeNull();
  });
});

describe('lrc → SyncedLyrics', () => {
  it('parses lines, drops gap markers and ends each line at the next', () => {
    const s = syncedFrom(LRC, 200_400)!;
    expect(s.kind).toBe('synced');
    expect(s.source).toBe('LRCLIB');
    expect(s.lines.map((l) => l.text)).toEqual(['paper lanterns drifting', 'counting tiles at noon', 'a kettle hums in blue']);
    expect(s.lines[0]).toMatchObject({ startMs: 1000, endMs: 4500 });
    expect(s.lines[1]).toMatchObject({ startMs: 4500, endMs: 8000 });
    expect(s.lines[0].words.map((w) => w.text)).toEqual(['paper', 'lanterns', 'drifting']);
  });
  it('no timed lines → null', () => {
    expect(syncedFrom('just words, no tags', 1000)).toBeNull();
  });
  it('plain text collapses blank runs', () => {
    expect(plainLines('\nfirst line\n\n\nsecond line\n\n')).toEqual(['first line', '', 'second line']);
  });
});

describe('lyricsView', () => {
  it('synced for the current track, parsed once per message', () => {
    const m = msg();
    const v = lyricsView(m, np());
    expect(v.kind).toBe('synced');
    const again = lyricsView(m, np({ posMs: 5000, at: 2000 }));
    expect(again.kind === 'synced' && v.kind === 'synced' && again.lyrics === v.lyrics).toBe(true);
  });
  it('unsynced lyrics show as still text', () => {
    const v = lyricsView(msg({ synced: null, plain: 'lantern light\nsoft rain' }), np());
    expect(v).toEqual({ kind: 'plain', key: KEY, lines: ['lantern light', 'soft rain'] });
  });
  it('track change clears the old lyrics: a message for another key is ignored', () => {
    const next = np({ title: 'Other Song', durMs: 180_000 });
    const v = lyricsView(msg(), next);
    expect(v.kind).toBe('loading');
    // Once the new track's answer arrives, it shows.
    const v2 = lyricsView(msg({ track_key: 'The Grids\u001fOther Song\u001f180', synced: null, plain: null, status: 'none' }), next);
    expect(v2).toMatchObject({ kind: 'none', reason: 'none' });
  });
  it('none, error and disabled are calm "no lyrics" states', () => {
    expect(lyricsView(msg({ status: 'none', synced: null }), np())).toMatchObject({ kind: 'none', reason: 'none' });
    expect(lyricsView(msg({ status: 'error', synced: null }), np())).toMatchObject({ kind: 'none', reason: 'error' });
    expect(lyricsView(msg({ status: 'disabled', synced: null }), np())).toMatchObject({ kind: 'none', reason: 'disabled' });
    // ok with nothing usable is none too.
    expect(lyricsView(msg({ synced: '', plain: '  ' }), np())).toMatchObject({ kind: 'none' });
  });
  it('no media: the host\'s empty-key answer means idle (or disabled)', () => {
    expect(lyricsView(msg({ track_key: '', status: 'none', synced: null }), null)).toEqual({ kind: 'idle' });
    expect(lyricsView(msg({ track_key: '', status: 'disabled', synced: null }), null)).toMatchObject({ kind: 'none', reason: 'disabled' });
    expect(lyricsView(null, np({ title: null }))).toEqual({ kind: 'idle' });
  });
  it('never waits forever', () => {
    expect(lyricsView(null, np())).toMatchObject({ kind: 'loading' });
    expect(lyricsView(null, np(), true)).toMatchObject({ kind: 'none', reason: 'timeout' });
  });
});

describe('LyricsClock', () => {
  it('extrapolates from the frame time while playing and holds while paused', () => {
    let now = 10_000;
    const c = new LyricsClock(() => now);
    c.sync(np({ posMs: 30_000, at: 10_000 }));
    expect(c.position()).toBe(30_000);
    now = 12_500;
    expect(c.position()).toBe(32_500);
    c.sync(np({ posMs: 32_500, playing: false, at: 12_500 }));
    now = 20_000;
    expect(c.position()).toBe(32_500);
    expect(c.playing).toBe(false);
  });
  it('a frame received earlier counts its age; small jitter is smoothed, a seek jumps', () => {
    let now = 5000;
    const c = new LyricsClock(() => now);
    c.sync(np({ posMs: 1000, at: 4000 })); // arrived 1 s ago
    expect(c.position()).toBe(2000);
    now = 6000;
    c.sync(np({ posMs: 2950, at: 6000 })); // 50 ms behind: jitter, ignored
    expect(c.position()).toBe(3000);
    now = 6001;
    c.sync(np({ posMs: 60_000, at: 6001 })); // seek
    expect(c.position()).toBe(60_000);
  });
  it('a new track re-anchors even within the jitter window', () => {
    let now = 0;
    const c = new LyricsClock(() => now);
    c.sync(np({ posMs: 100, at: 0 }));
    now = 1;
    c.sync(np({ title: 'Next', posMs: 50, at: 1 }));
    expect(c.position()).toBe(50);
  });
});
