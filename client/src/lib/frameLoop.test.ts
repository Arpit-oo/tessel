import { describe, expect, it } from 'vitest';
import { createFrameLoop } from './frameLoop';

/** A fake requestAnimationFrame driven by hand, with a fake clock. */
function fakeRaf() {
  let now = 0;
  let queue: ((t: number) => void)[] = [];
  return {
    now: () => now,
    raf: (cb: (t: number) => void) => { queue.push(cb); return queue.length; },
    caf: () => { queue = []; },
    pending: () => queue.length,
    /** Advance 16 ms and run the queued callbacks. */
    tick() {
      now += 16;
      const q = queue;
      queue = [];
      q.forEach((cb) => cb(now));
    },
  };
}

describe('visualizer frame loop', () => {
  it('raf_stops_when_frames_stop', () => {
    const r = fakeRaf();
    let steps = 0;
    // `step` reports settled at once: only the frame window keeps the loop alive.
    const loop = createFrameLoop({ step: () => { steps++; return false; }, idleMs: 250, ...r });
    loop.frame();
    for (let i = 0; i < 10; i++) r.tick(); // 160 ms after the frame: still running
    expect(r.pending()).toBe(1);
    for (let i = 0; i < 10; i++) r.tick(); // 320 ms: past the window, settled
    expect(r.pending()).toBe(0);
    const ran = steps;
    for (let i = 0; i < 30; i++) r.tick();
    expect(steps).toBe(ran); // nothing runs while idle
  });

  it('raf_keeps_running_until_settled', () => {
    const r = fakeRaf();
    let moving = 40; // still easing for 40 steps after the last frame
    const loop = createFrameLoop({ step: () => --moving > 0, idleMs: 250, ...r });
    loop.frame();
    for (let i = 0; i < 30; i++) r.tick(); // 480 ms: window over, values still moving
    expect(r.pending()).toBe(1);
    for (let i = 0; i < 15; i++) r.tick();
    expect(r.pending()).toBe(0);
  });

  it('raf_restarts_on_new_frame', () => {
    const r = fakeRaf();
    let steps = 0;
    const loop = createFrameLoop({ step: () => { steps++; return false; }, idleMs: 100, ...r });
    loop.frame();
    for (let i = 0; i < 20; i++) r.tick();
    expect(r.pending()).toBe(0);
    const before = steps;
    loop.frame(); // a new frame restarts it
    expect(r.pending()).toBe(1);
    r.tick();
    expect(steps).toBe(before + 1);
    // kick() draws once more without opening a frame window (resize, colour change).
    for (let i = 0; i < 20; i++) r.tick();
    loop.kick();
    r.tick();
    expect(r.pending()).toBe(0);
    loop.stop();
  });
});
