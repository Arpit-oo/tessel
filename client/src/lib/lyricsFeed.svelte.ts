/**
 * The lyrics feed: while the lyrics screen or any lyrics card is up, this session is subscribed
 * (`lyrics_sub`) and keeps the newest `lyrics` message; the view for the track playing now is
 * derived from it (lib/lyrics.ts). Subscriptions are counted, re-sent after a reconnect, and the
 * view never waits for an answer forever.
 */
import { live } from './live.svelte';
import { LyricsClock, lyricsView, trackKey, type LyricsMsg, type LyricsView } from './lyrics';
import type { ClientMsg, LyricsLook } from './protocol';
import type { NowPlayingView } from './widgets';

/** The host gives LRCLIB 6 s; after this long without an answer the screen stops waiting. */
const ANSWER_MS = 10_000;

export class LyricsFeed {
  #send: ((m: ClientMsg) => boolean) | null = null;
  #users = 0;
  /** Page hidden, app in the background or screensaver up: nobody can see lyrics. */
  #hidden = false;
  /** Newest message, whatever track it is for (a later now-playing frame may match it). */
  #msg = $state.raw<LyricsMsg | null>(null);
  /** The track key the answer timer runs for, and whether it ran out. */
  #waitKey: string | null = null;
  #timer: ReturnType<typeof setTimeout> | undefined;
  #timedOut = $state(false);
  readonly #now: () => NowPlayingView | null;
  readonly clock = new LyricsClock();
  /** This device's lyrics look from the latest snapshot (lyrics cards draw in it). */
  look = $state<LyricsLook>({ style: 'fisheye', font: 'jakarta', background: 'auto', glow: 'music' });

  /** The view for what's playing now. */
  readonly view: LyricsView = $derived(lyricsView(this.#msg, this.#nowPlaying(), this.#timedOut));

  /** `now`: the now-playing frame (tests pass their own). */
  constructor(now: () => NowPlayingView | null = () => live.nowPlaying) {
    this.#now = now;
  }

  #nowPlaying() {
    return this.#now();
  }

  /** Subscribed: someone shows lyrics and they can be seen. */
  get subscribed(): boolean {
    return this.#users > 0 && !this.#hidden;
  }

  /** Where to send `lyrics_sub` (App / the PC editor, once connected). */
  attach(send: (m: ClientMsg) => boolean) {
    this.#send = send;
  }

  /** The connection (re)opened: the host forgot the subscription with the old session. */
  reconnected() {
    if (!this.subscribed) return;
    this.#send?.({ t: 'lyrics_sub', on: true });
    this.#arm();
  }

  /** Start showing lyrics; returns the release function. Use from `$effect`. */
  retain(): () => void {
    const was = this.subscribed;
    this.#users++;
    this.#changed(was);
    let released = false;
    return () => {
      if (released) return;
      released = true;
      const before = this.subscribed;
      this.#users--;
      this.#changed(before);
    };
  }

  /**
   * Nobody can see lyrics (page hidden, app backgrounded, screensaver): unsubscribe, so the PC
   * doesn't ask LRCLIB about every song; subscribe again on return.
   */
  setHidden(hidden: boolean) {
    const was = this.subscribed;
    this.#hidden = hidden;
    this.#changed(was);
  }

  #changed(was: boolean) {
    const now = this.subscribed;
    if (now === was) return;
    this.#send?.({ t: 'lyrics_sub', on: now });
    if (now) this.#arm();
    else clearTimeout(this.#timer);
  }

  /** (Re)start waiting for an answer for the track playing now. */
  #arm() {
    this.#waitKey = trackKey(this.#now());
    this.#timedOut = false;
    clearTimeout(this.#timer);
    this.#timer = setTimeout(() => (this.#timedOut = true), ANSWER_MS);
  }

  ingest(m: LyricsMsg) {
    this.#msg = { track_key: m.track_key, synced: m.synced, plain: m.plain, status: m.status };
  }

  /**
   * Call when the now-playing frame changes: keeps the clock in step and, while subscribed,
   * (re)arms the answer timer for a new track.
   */
  tick() {
    const np = this.#now();
    this.clock.sync(np);
    const key = trackKey(np);
    if (key === this.#waitKey) return;
    if (this.subscribed) this.#arm();
    else this.#waitKey = null;
  }
}

export const lyricsFeed = new LyricsFeed();
