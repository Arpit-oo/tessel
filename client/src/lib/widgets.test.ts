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
    expect(widgetHas(tile({ kind: 'timer', minutes: 25 }), null)).toEqual({ tap: true, long: true, double: false, hold: false });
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
});
