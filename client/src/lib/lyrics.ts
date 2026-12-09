/**
 * Lyrics for the lyrics screen and lyrics cards: the host's `lyrics` message (raw LRCLIB text) is
 * parsed with Bountiful Lyrics' own code, matched to the track now playing, and timed by a clock
 * extrapolated from the now-playing position. Pure: no DOM, no Svelte state.
 */
import { parseLrc } from '@bountiful/core/lyrics/lrc';
import type { SyncedLyrics } from '@bountiful/core/lyrics/model';
import { PlaybackClock } from '@bountiful/core/timing/clock';
import { buildSyncedLyrics } from '@bountiful/core/timing/estimate';
import { positionAt, type NowPlayingView } from './widgets';

export type LyricsStatus = 'ok' | 'none' | 'disabled' | 'error';

/** Host → client (crates/tessel-host/src/protocol.rs `ServerMsg::Lyrics`). */
export interface LyricsMsg {
  track_key: string;
  synced: string | null;
  plain: string | null;
  status: LyricsStatus;
}

/** What the lyrics screen shows for the current track. */
export type LyricsView =
  /** Lines timed to the music. */
  | { kind: 'synced'; key: string; lyrics: SyncedLyrics }
  /** Words without timing: shown as still text. */
  | { kind: 'plain'; key: string; lines: string[] }
  /** Asked, no answer yet. */
  | { kind: 'loading'; key: string | null }
  /** Nothing playing on the PC. */
  | { kind: 'idle' }
  /** LRCLIB has none, can't be reached, or lyrics are turned off on the PC. */
  | { kind: 'none'; key: string | null; reason: Exclude<LyricsStatus, 'ok'> | 'timeout' };

const SEP = '\u001f';

/**
 * The host's key for a now-playing value (lyrics.rs `track_of`): trimmed artist, title and the
 * duration in whole seconds (rounded half up), joined by U+001F. `null` with no now-playing data.
 */
export function trackKey(np: Pick<NowPlayingView, 'artist' | 'title' | 'durMs'> | null): string | null {
  if (!np) return null;
  const dur = Math.floor((Math.max(0, np.durMs) + 500) / 1000);
  return `${(np.artist ?? '').trim()}${SEP}${(np.title ?? '').trim()}${SEP}${dur}`;
}

/** A message belongs to the track on screen: same key, or "nothing yet" (`""`) with no track known. */
export function matches(msg: LyricsMsg, key: string | null): boolean {
  return msg.track_key === (key ?? '');
}

/** Plain lyrics → display lines; runs of blank lines collapse to one gap. */
export function plainLines(text: string): string[] {
  const out: string[] = [];
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.trim();
    if (line === '' && (out.length === 0 || out[out.length - 1] === '')) continue;
    out.push(line);
  }
  while (out.length && out[out.length - 1] === '') out.pop();
  return out;
}

/** LRC text → Bountiful's timed lyrics (estimated word timing), or `null` if it has no timed words. */
export function syncedFrom(lrc: string, durMs: number): SyncedLyrics | null {
  const lyrics = buildSyncedLyrics(parseLrc(lrc), 'LRCLIB', durMs);
  return lyrics.lines.length > 0 ? lyrics : null;
}

/**
 * Parsed once per message (and duration): the view is derived on every now-playing frame, and the
 * same lyrics object keeps the Stage from laying the song out again.
 */
const PARSED = new WeakMap<LyricsMsg, { durMs: number; synced: SyncedLyrics | null; lines: string[] }>();
function parsed(msg: LyricsMsg, durMs: number) {
  const hit = PARSED.get(msg);
  if (hit && hit.durMs === durMs) return hit;
  const out = { durMs, synced: msg.synced ? syncedFrom(msg.synced, durMs) : null, lines: msg.plain ? plainLines(msg.plain) : [] };
  PARSED.set(msg, out);
  return out;
}

/**
 * The view for the track playing now (`np`, its key `key`) given the newest lyrics message.
 * A message for another track is ignored: an old song's lines never show over a new one.
 * `timedOut`: the host hasn't answered for this track in a long while.
 */
export function lyricsView(msg: LyricsMsg | null, np: NowPlayingView | null, timedOut = false): LyricsView {
  const key = trackKey(np);
  if (msg && matches(msg, key)) {
    if (msg.status === 'ok') {
      const { synced, lines } = parsed(msg, np?.durMs ?? 0);
      if (synced) return { kind: 'synced', key: msg.track_key, lyrics: synced };
      if (lines.length) return { kind: 'plain', key: msg.track_key, lines };
      return { kind: 'none', key, reason: 'none' };
    }
    // Disabled says so even with nothing playing; otherwise an empty player is just idle.
    if (msg.status !== 'disabled' && !np?.title) return { kind: 'idle' };
    return { kind: 'none', key, reason: msg.status };
  }
  if (np && !np.title) return { kind: 'idle' };
  if (timedOut) return np ? { kind: 'none', key, reason: 'timeout' } : { kind: 'idle' };
  return { kind: 'loading', key };
}

/**
 * Playback position for the lyrics: the host's `pos_ms` extrapolated from when the frame arrived,
 * smoothed by Bountiful's clock (small report jitter never steps the words backward). A new track,
 * play/pause or a seek re-anchors at once.
 */
export class LyricsClock {
  readonly #clock: PlaybackClock;
  readonly #now: () => number;
  #key: string | null = null;
  #at = -1;

  constructor(now: () => number = () => Date.now()) {
    this.#now = now;
    this.#clock = new PlaybackClock(now);
  }

  /** A now-playing frame (call for each new one; repeats of the same frame are ignored). */
  sync(np: NowPlayingView | null) {
    if (!np) return;
    const key = trackKey(np);
    if (np.at === this.#at && key === this.#key) return;
    const changed = key !== this.#key;
    this.#key = key;
    this.#at = np.at;
    this.#clock.sync(positionAt(np, this.#now()), np.playing, changed);
  }

  /** Position now, in ms. */
  position(): number {
    return Math.max(0, this.#clock.position());
  }

  get playing(): boolean {
    return this.#clock.isPlaying();
  }
}
