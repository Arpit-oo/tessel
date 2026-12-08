/**
 * The lyrics feed: while the lyrics screen or any lyrics card is up, this session is subscribed
 * (`lyrics_sub`) and keeps the newest `lyrics` message; the view for the track playing now is
 * derived from it (lib/lyrics.ts). Subscriptions are counted, re-sent after a reconnect, and the
 * view never waits for an answer forever.
 */
import { live } from './live.svelte';
import { LyricsClock, lyricsView, trackKey, type LyricsMsg, type LyricsView } from './lyrics';
import type { ClientMsg, LyricsLook } from './protocol';

/** The host gives LRCLIB 6 s; after this long without an answer the screen stops waiting. */
const ANSWER_MS = 10_000;

class LyricsFeed {
  #send: ((m: ClientMsg) => boolean) | null = null;
  #users = 0;
  /** Newest message, whatever track it is for (a later now-playing frame may match it). */
  #msg = $state.raw<LyricsMsg | null>(null);
  /** The track key the answer timer runs for, and whether it ran out. */
  #waitKey: string | null = null;
  #timer: ReturnType<typeof setTimeout> | undefined;
  #timedOut = $state(false);
  readonly clock = new LyricsClock();
  /** This device's lyrics look from the latest snapshot (lyrics cards draw in it). */
  look = $state<LyricsLook>({ style: 'fisheye', font: 'jakarta', background: 'auto', glow: 'music' });

  /** The view for what's playing now. */
  readonly view: LyricsView = $derived(lyricsView(this.#msg, live.nowPlaying, this.#timedOut));

  /** Where to send `lyrics_sub` (App / the PC editor, once connected). */
  attach(send: (m: ClientMsg) => boolean) {
    this.#send = send;
  }

  /** The connection (re)opened: the host forgot the subscription with the old session. */
  reconnected() {
    if (this.#users > 0) this.#send?.({ t: 'lyrics_sub', on: true });
  }

  /** Start showing lyrics; returns the release function. Use from `$effect`. */
  retain(): () => void {
    if (this.#users++ === 0) this.#send?.({ t: 'lyrics_sub', on: true });
    let released = false;
    return () => {
      if (released) return;
      released = true;
      if (--this.#users === 0) this.#send?.({ t: 'lyrics_sub', on: false });
    };
  }

  ingest(m: LyricsMsg) {
    this.#msg = { track_key: m.track_key, synced: m.synced, plain: m.plain, status: m.status };
  }

  /**
   * Call when the now-playing frame changes: keeps the clock in step and (re)arms the answer
   * timer for a new track.
   */
  tick() {
    const np = live.nowPlaying;
    this.clock.sync(np);
    const key = trackKey(np);
    if (key === this.#waitKey) return;
    this.#waitKey = key;
    this.#timedOut = false;
    clearTimeout(this.#timer);
    this.#timer = setTimeout(() => (this.#timedOut = true), ANSWER_MS);
  }
}

export const lyricsFeed = new LyricsFeed();
