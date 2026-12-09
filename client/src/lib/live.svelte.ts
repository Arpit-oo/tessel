/**
 * Live data the host streams outside the snapshot: widget payloads per tile, the latest now-playing
 * state (also shown by the screensaver), visualizer frames, and the host clock.
 */
import { SvelteMap } from 'svelte/reactivity';
import { decodeFrame, mergeNowPlaying, pickTint, type NowPlayingView, type NowPlayingWire } from './widgets';

/** Tile ids of widget previews (card editor gallery): sample data the host never sends or clears. */
export const PREVIEW_PREFIX = '@preview/';

class Live {
  /** Widget payload per tile id. Now-playing tiles hold a resolved `NowPlayingView`. */
  readonly tiles = new SvelteMap<string, unknown>();
  /** Latest now-playing state from any tile (the screensaver strip and the tint use it). */
  nowPlaying = $state.raw<NowPlayingView | null>(null);
  /** Album-art tint while something with colourful art is loaded; `null` → accent. */
  readonly tint = $derived(this.nowPlaying?.title ? pickTint(this.nowPlaying.palette) : null);
  readonly #art = new Map<string, string>();

  /** A `widget` message. `kind` is the tile's widget kind from the current snapshot, if known. */
  ingest(tile: string, kind: string | undefined, data: unknown) {
    if ((kind === 'now_playing' || kind === 'lyrics') && data && typeof data === 'object') {
      const np = mergeNowPlaying(this.#art, data as NowPlayingWire);
      this.nowPlaying = np;
      this.tiles.set(tile, np);
      return;
    }
    this.tiles.set(tile, data);
  }

  /** Drop payloads of tiles no longer on screen (their next payload arrives on `Visible`). Previews stay. */
  retain(ids: Iterable<string>) {
    const keep = new Set(ids);
    for (const id of [...this.tiles.keys()]) if (!keep.has(id) && !id.startsWith(PREVIEW_PREFIX)) this.tiles.delete(id);
  }
}

export const live = new Live();

// ── Visualizer frames: plain (non-reactive) state, read by the canvas loop each frame. ──

type FrameListener = (bands: Float32Array) => void;
const frameListeners = new Set<FrameListener>();

/** A binary WebSocket message. Returns false if it wasn't a visualizer frame. */
export function ingestBinary(buf: ArrayBuffer): boolean {
  const f = decodeFrame(buf);
  if (!f) return false;
  for (const l of frameListeners) l(f);
  return true;
}

export function onFrame(l: FrameListener): () => void {
  frameListeners.add(l);
  return () => frameListeners.delete(l);
}

// ── Host clock: ticks on host-second boundaries while something displays it. ──

class HostClock {
  /** Host time − local time (ms), from the latest snapshot. */
  offset = $state(0);
  #local = $state(Date.now());
  #users = 0;
  #timer: ReturnType<typeof setTimeout> | undefined;

  /** Host wall-clock ms, updated every second while retained. */
  get now(): number {
    return this.#local + this.offset;
  }

  /** Start ticking (if not already); returns the release function. Use from `$effect`. */
  retain(): () => void {
    if (this.#users++ === 0) this.#tick();
    return () => {
      if (--this.#users === 0) {
        clearTimeout(this.#timer);
        this.#timer = undefined;
      }
    };
  }

  #tick = () => {
    this.#local = Date.now();
    const ms = (this.#local + this.offset) % 1000;
    this.#timer = setTimeout(this.#tick, 1000 - ms + 4);
  };
}

export const hostClock = new HostClock();
