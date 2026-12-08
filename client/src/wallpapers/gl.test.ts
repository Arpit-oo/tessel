import { describe, expect, it } from 'vitest';
import { createLiveLoop } from './gl';

/** Hand-driven requestAnimationFrame at 60 Hz, and a document whose visibility we flip. */
function fakes() {
  let now = 0;
  let queue: ((t: number) => void)[] = [];
  const doc = Object.assign(new EventTarget(), { hidden: false });
  return {
    doc,
    now: () => now,
    raf: (cb: (t: number) => void) => { queue.push(cb); return queue.length; },
    caf: () => { queue = []; },
    pending: () => queue.length,
    tick(n = 1) {
      for (let i = 0; i < n; i++) {
        now += 1000 / 60;
        const q = queue;
        queue = [];
        q.forEach((cb) => cb(now));
      }
    },
    setHidden(h: boolean) {
      doc.hidden = h;
      doc.dispatchEvent(new Event('visibilitychange'));
    },
  };
}

describe('live wallpaper loop', () => {
  it('caps_fps_by_tier', () => {
    const f = fakes();
    let draws = 0;
    const loop = createLiveLoop({ draw: () => draws++, ...f });
    f.tick(60); // one second at 60 Hz
    expect(draws).toBeGreaterThanOrEqual(29);
    expect(draws).toBeLessThanOrEqual(31);
    draws = 0;
    loop.setTier(2);
    f.tick(60);
    expect(draws).toBeGreaterThanOrEqual(14);
    expect(draws).toBeLessThanOrEqual(16);
    // Tier 3: one still frame, then nothing scheduled.
    draws = 0;
    loop.setTier(3);
    f.tick(60);
    expect(draws).toBe(1);
    expect(f.pending()).toBe(0);
    loop.stop();
  });

  it('loop_pauses_when_hidden', () => {
    const f = fakes();
    let draws = 0;
    const dts: number[] = [];
    const loop = createLiveLoop({ draw: () => draws++, onFrame: (dt) => dts.push(dt), ...f });
    f.tick(10);
    expect(draws).toBeGreaterThan(0);
    f.setHidden(true);
    expect(f.pending()).toBe(0);
    const before = draws;
    f.tick(120);
    expect(draws).toBe(before);
    f.setHidden(false);
    expect(f.pending()).toBe(1);
    f.tick(10);
    expect(draws).toBeGreaterThan(before);
    // The hidden gap never reaches the governor as one giant frame.
    expect(Math.max(...dts)).toBeLessThan(40);

    // Screensaver: paused the same way.
    loop.setPaused(true);
    expect(f.pending()).toBe(0);
    const paused = draws;
    f.tick(60);
    expect(draws).toBe(paused);
    loop.setPaused(false);
    f.tick(10);
    expect(draws).toBeGreaterThan(paused);

    // Stopped for good: visibility no longer restarts it.
    loop.stop();
    f.setHidden(true);
    f.setHidden(false);
    expect(f.pending()).toBe(0);
  });
});
