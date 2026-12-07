import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createIdleTimer } from '../lib/idle';
import { digitsFor, meridiem } from './flip';

// Local-time dates: digitsFor reads local hours/minutes/seconds.
const at = (h: number, m: number, s = 0) => new Date(2026, 11, 8, h, m, s);

describe('flip clock digits', () => {
  it('digits_24h', () => {
    expect(digitsFor(at(9, 5, 7), { seconds: false, h24: true })).toEqual(['0', '9', '0', '5']);
    expect(digitsFor(at(23, 59, 59), { seconds: false, h24: true })).toEqual(['2', '3', '5', '9']);
    expect(digitsFor(at(0, 0), { seconds: false, h24: true })).toEqual(['0', '0', '0', '0']);
  });

  it('digits_12h_with_seconds', () => {
    // A leading hour zero is a blank flap in 12-hour mode; midnight and noon read 12.
    expect(digitsFor(at(21, 4, 9), { seconds: true, h24: false })).toEqual([' ', '9', '0', '4', '0', '9']);
    expect(digitsFor(at(0, 30, 0), { seconds: true, h24: false })).toEqual(['1', '2', '3', '0', '0', '0']);
    expect(digitsFor(at(12, 0, 59), { seconds: true, h24: false })).toEqual(['1', '2', '0', '0', '5', '9']);
    expect(meridiem(at(0, 30))).toBe('AM');
    expect(meridiem(at(12, 0))).toBe('PM');
  });
});

describe('idle timer', () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it('idle_timer_triggers_after_n_minutes', () => {
    let idle = 0;
    const t = createIdleTimer({ minutes: 5, onIdle: () => idle++ });
    vi.advanceTimersByTime(4 * 60_000);
    t.touch(); // activity restarts the countdown
    vi.advanceTimersByTime(4 * 60_000 + 59_000);
    expect(idle).toBe(0);
    vi.advanceTimersByTime(1_000);
    expect(idle).toBe(1);
    // Fires once per idle period, then again only after the next touch.
    vi.advanceTimersByTime(30 * 60_000);
    expect(idle).toBe(1);
    t.touch();
    vi.advanceTimersByTime(5 * 60_000);
    expect(idle).toBe(2);

    // Changing the period re-arms from now; 0 disables.
    t.setMinutes(1);
    vi.advanceTimersByTime(60_000);
    expect(idle).toBe(3);
    t.setMinutes(0);
    t.touch();
    vi.advanceTimersByTime(60 * 60_000);
    expect(idle).toBe(3);
    t.stop();
  });

  it('paused_idle_timer_never_fires', () => {
    let idle = 0;
    const t = createIdleTimer({ minutes: 1, onIdle: () => idle++ });
    t.setPaused(true); // e.g. a permission card is waiting
    vi.advanceTimersByTime(10 * 60_000);
    expect(idle).toBe(0);
    t.setPaused(false); // counts a full period from the unpause
    vi.advanceTimersByTime(59_000);
    expect(idle).toBe(0);
    vi.advanceTimersByTime(1_000);
    expect(idle).toBe(1);
    t.stop();
  });
});
