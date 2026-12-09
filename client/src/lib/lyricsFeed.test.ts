import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { LyricsFeed } from './lyricsFeed.svelte';
import type { ClientMsg } from './protocol';
import type { NowPlayingView } from './widgets';

// Invented placeholder lines only.
const LRC = '[00:01.00]paper lanterns drifting\n[00:04.50]counting tiles at noon';

const song = (title: string): NowPlayingView => ({
  title, artist: 'The Grids', album: 'Mosaic', playing: true, posMs: 0, durMs: 200_400,
  at: 1000, artUrl: null, artHash: null, palette: null,
});

function setup() {
  let now: NowPlayingView | null = song('Tile Song');
  const sent: ClientMsg[] = [];
  const feed = new LyricsFeed(() => now);
  feed.attach((m) => (sent.push(m), true));
  return { feed, sent, play: (np: NowPlayingView | null) => { now = np; feed.tick(); } };
}

describe('lyrics feed', () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it('opening lyrics long into a song waits again instead of showing a timeout', () => {
    const { feed, play } = setup();
    play(song('Tile Song'));
    // Nobody subscribed for 30 s: no answer could have come.
    vi.advanceTimersByTime(30_000);
    const release = feed.retain();
    expect(feed.view.kind).toBe('loading');
    vi.advanceTimersByTime(9_000);
    expect(feed.view.kind).toBe('loading');
    vi.advanceTimersByTime(2_000);
    expect(feed.view).toMatchObject({ kind: 'none', reason: 'timeout' });
    release();
  });

  it('a track change while unsubscribed does not arm the timer; reconnect re-arms it', () => {
    const { feed, play } = setup();
    const release = feed.retain();
    vi.advanceTimersByTime(11_000);
    expect(feed.view.kind).toBe('none');
    feed.reconnected();
    expect(feed.view.kind).toBe('loading');
    release();
    play(song('Other Song'));
    vi.advanceTimersByTime(20_000);
    const again = feed.retain();
    expect(feed.view.kind).toBe('loading');
    feed.ingest({ track_key: 'The Grids\u001fOther Song\u001f200', synced: LRC, plain: null, status: 'ok' });
    expect(feed.view.kind).toBe('synced');
    again();
  });

  it('unsubscribes while hidden and subscribes again on return', () => {
    const { feed, sent } = setup();
    const a = feed.retain();
    const b = feed.retain();
    expect(sent).toEqual([{ t: 'lyrics_sub', on: true }]);
    feed.setHidden(true);
    expect(sent.at(-1)).toEqual({ t: 'lyrics_sub', on: false });
    // Hidden: no answer is coming, so no timeout either.
    vi.advanceTimersByTime(20_000);
    feed.reconnected();
    expect(sent).toHaveLength(2);
    feed.setHidden(false);
    expect(sent.at(-1)).toEqual({ t: 'lyrics_sub', on: true });
    expect(feed.view.kind).toBe('loading');
    a();
    expect(sent).toHaveLength(3);
    b();
    expect(sent.at(-1)).toEqual({ t: 'lyrics_sub', on: false });
    // Hidden with nobody showing lyrics: nothing to send.
    feed.setHidden(true);
    feed.setHidden(false);
    expect(sent).toHaveLength(4);
  });
});
