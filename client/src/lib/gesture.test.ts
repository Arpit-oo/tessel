import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createPressTracker, type GestureEvent, type Has } from './gesture';

const has = (h: Partial<Has>): Has => ({ tap: false, long: false, double: false, hold: false, ...h });

function setup(tiles: Record<string, Partial<Has>>) {
  const events: GestureEvent[] = [];
  const t = createPressTracker({
    has: (id) => (tiles[id] ? has(tiles[id]) : undefined),
    emit: (e) => events.push(e),
  });
  return { t, events };
}

describe('press tracker', () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it('tap_fires_on_lift', () => {
    const { t, events } = setup({ a: { tap: true } });
    t.down('a', 10, 10, 0);
    vi.advanceTimersByTime(100);
    expect(events).toEqual([]);
    t.up(100);
    expect(events).toEqual([{ tile: 'a', kind: 'tap' }]);
  });

  it('slide_off_cancels', () => {
    const { t, events } = setup({ a: { tap: true, hold: true } });
    t.down('a', 10, 10, 0);
    t.move(10, 30, 50); // 20 px vertical: beyond 12 px slop, not a swipe
    vi.advanceTimersByTime(2000);
    t.up(2000);
    expect(events).toEqual([]);
  });

  it('swipe_never_presses', () => {
    const { t, events } = setup({ a: { tap: true, long: true, hold: true, double: true } });
    t.down('a', 100, 100, 0);
    t.move(130, 102, 30);
    t.move(160, 104, 60);
    t.up(80);
    vi.advanceTimersByTime(2000);
    expect(events).toEqual([{ swipe: 'right' }]);

    events.length = 0;
    t.down('a', 200, 100, 3000);
    t.move(150, 100, 3040);
    t.up(3060);
    vi.advanceTimersByTime(2000);
    expect(events).toEqual([{ swipe: 'left' }]);
  });

  it('long_press_at_500ms', () => {
    const { t, events } = setup({ a: { tap: true, long: true } });
    t.down('a', 0, 0, 0);
    vi.advanceTimersByTime(499);
    expect(events).toEqual([]);
    vi.advanceTimersByTime(1);
    expect(events).toEqual([{ tile: 'a', kind: 'long' }]);
    t.up(700);
    expect(events).toEqual([{ tile: 'a', kind: 'long' }]); // no tap after a long press
  });

  it('hold_fires_at_800ms_not_before', () => {
    const { t, events } = setup({ a: { hold: true } });
    t.down('a', 0, 0, 0);
    vi.advanceTimersByTime(799);
    expect(events).toEqual([]);
    vi.advanceTimersByTime(1);
    expect(events).toEqual([{ tile: 'a', kind: 'hold' }]);
    t.up(900);
    expect(events).toHaveLength(1);

    // Released early: nothing.
    events.length = 0;
    t.down('a', 0, 0, 1000);
    vi.advanceTimersByTime(700);
    t.up(1700);
    vi.advanceTimersByTime(1000);
    expect(events).toEqual([]);
  });

  it('double_tap_within_250ms', () => {
    const { t, events } = setup({ d: { tap: true, double: true }, s: { tap: true } });
    // Two taps within 250 ms → one double, no tap.
    t.down('d', 0, 0, 0);
    t.up(50);
    expect(events).toEqual([]);
    vi.advanceTimersByTime(100);
    t.down('d', 0, 0, 150);
    t.up(200);
    vi.advanceTimersByTime(1000);
    expect(events).toEqual([{ tile: 'd', kind: 'double' }]);

    // One tap on a double tile → tap after the window.
    events.length = 0;
    t.down('d', 0, 0, 2000);
    t.up(2050);
    vi.advanceTimersByTime(249);
    expect(events).toEqual([]);
    vi.advanceTimersByTime(1);
    expect(events).toEqual([{ tile: 'd', kind: 'tap' }]);

    // A tile without `double` taps at once.
    events.length = 0;
    t.down('s', 0, 0, 4000);
    t.up(4050);
    expect(events).toEqual([{ tile: 's', kind: 'tap' }]);
  });

  it('cancel_drops_pending_double_tap', () => {
    const { t, events } = setup({ d: { tap: true, double: true } });
    t.down('d', 0, 0, 0);
    t.up(50);
    t.cancel(); // e.g. level change or pointercancel inside the double-tap window
    vi.advanceTimersByTime(1000);
    expect(events).toEqual([]);
  });

  it('long_and_hold_on_same_tile', () => {
    const { t, events } = setup({ a: { tap: true, long: true, hold: true } });
    // Lift between 500 and 800 ms → long (not at 500 ms: hold may still come).
    t.down('a', 0, 0, 0);
    vi.advanceTimersByTime(600);
    expect(events).toEqual([]);
    t.up(600);
    expect(events).toEqual([{ tile: 'a', kind: 'long' }]);

    // Kept down to 800 ms → hold only.
    events.length = 0;
    t.down('a', 0, 0, 1000);
    vi.advanceTimersByTime(800);
    t.up(1900);
    vi.advanceTimersByTime(500);
    expect(events).toEqual([{ tile: 'a', kind: 'hold' }]);

    // Short press → tap.
    events.length = 0;
    t.down('a', 0, 0, 3000);
    t.up(3100);
    expect(events).toEqual([{ tile: 'a', kind: 'tap' }]);
  });
});
