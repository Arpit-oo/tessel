import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { TileView } from './protocol';
import {
  createThrottle,
  decodeFrame,
  formatRate,
  gaugeReading,
  mergeNowPlaying,
  pickTint,
  NOW_PLAYING_FEED,
  pressHas,
  splitSub,
  visibleWidgets,
  widgetHas,
} from './widgets';

const tile = (w: TileView['widget'], has: Partial<TileView['has']> = {}): TileView => ({
  id: 'home/0,0',
  pos: [0, 0],
  span: [1, 1],
  key: null,
  label: null,
  icon: null,
  style: null,
  widget: w,
  has: { tap: false, long: false, double: false, hold: false, ...has },
  on: {},
  folder: false,
});

describe('widget press targets', () => {
  it('sub_targets_tap_only_on_their_widget', () => {
    const np = tile({ kind: 'now_playing' });
    expect(widgetHas(np, 'play')).toEqual({ tap: true, long: false, double: false, hold: false });
    expect(widgetHas(np, 'mute')).toBeUndefined();
    expect(widgetHas(tile({ kind: 'volume' }), 'mute')?.tap).toBe(true);
    expect(widgetHas(tile({ kind: 'volume' }), 'next')).toBeUndefined();
    // Plain tile id keeps the configured triggers.
    expect(widgetHas(tile({ kind: 'now_playing' }, { long: true }), null)).toEqual({ tap: false, long: true, double: false, hold: false });
  });

  it('timer_tile_has_tap_and_long', () => {
    expect(widgetHas(tile({ kind: 'timer', minutes: 25, mode: 'countdown' }), null)).toEqual({ tap: true, long: true, double: false, hold: false });
    // Its chips are tap targets.
    expect(widgetHas(tile({ kind: 'timer', minutes: 25, mode: 'countdown' }), 'm5')).toEqual({ tap: true, long: false, double: false, hold: false });
    expect(widgetHas(tile({ kind: 'timer', minutes: 25, mode: 'countdown' }), 'sw')?.tap).toBe(true);
  });

  it('clock_face_targets', () => {
    const clock = tile({ kind: 'clock', style: 'dot_matrix', seconds: false, h24: true, date: false });
    const np = { ...tile({ kind: 'now_playing' }), id: 'home/2,0' };
    const of = (id: string) => [clock, np].find((t) => t.id === id);
    const TAP = { tap: true, long: false, double: false, hold: false };
    // The face switch and the timer face (tap = start/pause, long = reset) and its chips.
    expect(pressHas('home/0,0#view', of)).toEqual(TAP);
    expect(pressHas('home/0,0#timer', of)).toEqual({ tap: true, long: true, double: false, hold: false });
    expect(pressHas('home/0,0#timer#m25', of)).toEqual(TAP);
    expect(pressHas('home/0,0#timer#mute', of)).toBeUndefined();
    // Only clock cards have them.
    expect(pressHas('home/2,0#view', of)).toBeUndefined();
    expect(pressHas('home/2,0#timer', of)).toBeUndefined();
    // Everything else as before.
    expect(pressHas('home/2,0#next', of)).toEqual(TAP);
    expect(pressHas('home/0,0', of)).toEqual(clock.has);
    expect(pressHas('nope', of)).toBeUndefined();
  });

  it('gauge_tile_taps', () => {
    expect(widgetHas(tile({ kind: 'gauge', metric: 'gpu' }), null)).toEqual({ tap: true, long: false, double: false, hold: false });
    expect(widgetHas(tile({ kind: 'gauge', metric: 'cpu' }), 'next')).toBeUndefined();
  });

  it('split_sub_only_known_suffixes', () => {
    expect(splitSub('home/2,0#next')).toEqual(['home/2,0', 'next']);
    expect(splitSub('home/2,0#weird')).toEqual(['home/2,0#weird', null]);
    expect(splitSub('home/2,0')).toEqual(['home/2,0', null]);
  });
});

describe('visualizer frames', () => {
  it('decode_frame_checks_tag_and_length', () => {
    const buf = new Uint8Array(49);
    buf[0] = 0x56;
    buf[1] = 255;
    buf[48] = 128;
    const f = decodeFrame(buf.buffer);
    expect(f?.length).toBe(48);
    expect(f?.[0]).toBe(1);
    expect(f?.[47]).toBeCloseTo(128 / 255);
    expect(decodeFrame(new Uint8Array(48).buffer)).toBeNull();
    const bad = new Uint8Array(49);
    bad[0] = 0x57;
    expect(decodeFrame(bad.buffer)).toBeNull();
  });
});

describe('slider throttle', () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it('throttle_30hz_sends_latest_and_final', () => {
    const sent: number[] = [];
    const th = createThrottle((v: number) => sent.push(v), 1000 / 30);
    th.push(0.1); // leading edge goes out at once
    th.push(0.2);
    th.push(0.3);
    expect(sent).toEqual([0.1]);
    vi.advanceTimersByTime(34);
    expect(sent).toEqual([0.1, 0.3]); // only the latest of the burst
    th.push(0.4);
    th.flush(); // release: final value right away
    expect(sent).toEqual([0.1, 0.3, 0.4]);
    vi.advanceTimersByTime(100);
    expect(sent).toEqual([0.1, 0.3, 0.4]); // nothing left pending
  });
});

describe('now playing', () => {
  it('art_cached_by_hash_when_frame_omits_it', () => {
    const cache = new Map<string, string>();
    const a = mergeNowPlaying(cache, { title: 'A', art: 'data:a', art_hash: 'h1', playing: true, pos_ms: 0, dur_ms: 1000 });
    expect(a.artUrl).toBe('data:a');
    const b = mergeNowPlaying(cache, { title: 'A', art_hash: 'h1', playing: false, pos_ms: 10, dur_ms: 1000 });
    expect(b.artUrl).toBe('data:a');
    const c = mergeNowPlaying(cache, { title: null, art: null, art_hash: null, playing: false });
    expect(c.artUrl).toBeNull();
  });

  it('tint_picks_a_vivid_readable_colour', () => {
    // Black and grey lose to the saturated red, which is lifted to a readable lightness.
    const t = pickTint(['#050505', '#808080', '#8a1010']);
    expect(t).not.toBeNull();
    const [r, g, b] = [1, 3, 5].map((i) => parseInt(t!.slice(i, i + 2), 16));
    expect(r).toBeGreaterThan(g + 60);
    expect(r).toBeGreaterThan(b + 60);
    expect(Math.max(r, g, b)).toBeGreaterThan(170);
    // All greys: no tint (fall back to the accent).
    expect(pickTint(['#101010', '#808080', '#f0f0f0'])).toBeNull();
    expect(pickTint(null)).toBeNull();
  });
});

describe('gauges', () => {
  it('gauge_reading_per_metric', () => {
    const d = { cpu: 42.5, ram: 71, gpu: 95, gpu_temp: 66, net_up: 1500, net_down: 2_500_000, levels: { cpu: 'normal', ram: 'amber', gpu: 'red', gpu_temp: 'normal' } };
    expect(gaugeReading('cpu', d)).toMatchObject({ value: 42.5, frac: 0.425, level: 'normal', text: '43', unit: '%' });
    expect(gaugeReading('ram', d)).toMatchObject({ level: 'amber' });
    expect(gaugeReading('gpu', d)).toMatchObject({ level: 'red' });
    expect(gaugeReading('gpu_temp', d)).toMatchObject({ text: '66', unit: '°C' });
    expect(gaugeReading('gpu', { cpu: 1 })).toBeNull(); // no NVIDIA GPU
    expect(gaugeReading('net', d)).toMatchObject({ value: 2_500_000, text: '2.4', unit: 'MB/s' });
  });

  it('format_rate', () => {
    expect(formatRate(0)).toEqual(['0', 'B/s']);
    expect(formatRate(900)).toEqual(['900', 'B/s']);
    expect(formatRate(15_360)).toEqual(['15', 'KB/s']);
    expect(formatRate(1_572_864)).toEqual(['1.5', 'MB/s']);
  });
});

describe('visible widgets', () => {
  const gauge = { ...tile({ kind: 'gauge', metric: 'cpu' }), id: 'g' };
  const np = { ...tile({ kind: 'now_playing' }), id: 'np' };
  const plain = { ...tile(null), id: 'p' };
  const base = { onDeck: true, hidden: false, asleep: false, needsArt: false };

  it('album_art_look_subscribes_to_the_feed_without_a_card', () => {
    expect(visibleWidgets({ ...base, shown: [gauge, plain] })).toEqual(['g']);
    expect(visibleWidgets({ ...base, shown: [gauge, plain], needsArt: true })).toEqual(['g', NOW_PLAYING_FEED]);
    // A now-playing card on screen already brings the art.
    expect(visibleWidgets({ ...base, shown: [gauge, np], needsArt: true })).toEqual(['g', 'np']);
    // Agents screen: no cards, but the wallpaper behind it still wants the art.
    expect(visibleWidgets({ ...base, shown: [gauge, np], onDeck: false, needsArt: true })).toEqual([NOW_PLAYING_FEED]);
    // Screensaver: only now playing.
    expect(visibleWidgets({ ...base, shown: [gauge, np], asleep: true })).toEqual(['np']);
    expect(visibleWidgets({ ...base, shown: [gauge], asleep: true, needsArt: true })).toEqual([NOW_PLAYING_FEED]);
    // Hidden page: nothing at all.
    expect(visibleWidgets({ ...base, shown: [gauge, np], hidden: true, needsArt: true })).toEqual([]);
  });

  it('clock_on_its_timer_face_shows_the_face', () => {
    const clock = { ...tile({ kind: 'clock', style: 'dot_matrix', seconds: false, h24: true, date: false }), id: 'c' };
    expect(visibleWidgets({ ...base, shown: [clock, gauge] })).toEqual(['c', 'g']);
    expect(visibleWidgets({ ...base, shown: [clock, gauge], timerFaces: new Set(['c', 'g']) })).toEqual(['c#timer', 'g']);
    // Keyed by the card's id, not its place: moved to another cell it still shows its face.
    const keyed = { ...clock, id: 'home/clock', key: 'clock', pos: [0, 0] as [number, number] };
    const moved = { ...keyed, pos: [3, 1] as [number, number] };
    const faces = new Set(['home/clock']);
    expect(visibleWidgets({ ...base, shown: [keyed], timerFaces: faces })).toEqual(['home/clock#timer']);
    expect(visibleWidgets({ ...base, shown: [moved], timerFaces: faces })).toEqual(['home/clock#timer']);
  });
});
