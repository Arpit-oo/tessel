import { describe, expect, it } from 'vitest';
import { QualityGovernor, type Tier } from './quality';

/** Feed `ms` worth of frames of `dt` each. */
function run(g: QualityGovernor, dt: number, ms: number) {
  for (let t = 0; t < ms; t += dt) g.frame(dt);
}

describe('QualityGovernor', () => {
  it('quality_steps_down_on_slow_frames', () => {
    const tiers: Tier[] = [];
    const g = new QualityGovernor((t) => tiers.push(t), 'auto');
    expect(g.tier).toBe(1);
    run(g, 25, 1800); // slow, but not for 2 s yet
    expect(tiers).toEqual([]);
    run(g, 25, 600);
    expect(tiers).toEqual([2]);
    expect(g.tier).toBe(2);
    run(g, 25, 2200);
    expect(tiers).toEqual([2, 3]);
    run(g, 25, 5000); // nothing below 3
    expect(tiers).toEqual([2, 3]);
  });

  it('quality_ignores_short_hitches', () => {
    const tiers: Tier[] = [];
    const g = new QualityGovernor((t) => tiers.push(t), 'auto');
    for (let i = 0; i < 20; i++) {
      run(g, 40, 400); // a hitch
      run(g, 16, 1000); // then smooth again
    }
    expect(tiers).toEqual([]);
  });

  it('quality_steps_up_when_fast_auto_only', () => {
    const tiers: Tier[] = [];
    const g = new QualityGovernor((t) => tiers.push(t), 'auto');
    run(g, 30, 2500);
    expect(g.tier).toBe(2);
    run(g, 10, 9000); // under 14 ms, but not for 10 s yet
    expect(g.tier).toBe(2);
    run(g, 10, 1500);
    expect(g.tier).toBe(1);
    expect(tiers).toEqual([2, 1]);

    // Best looks: pinned to tier 1, never steps down.
    const best: Tier[] = [];
    const b = new QualityGovernor((t) => best.push(t), 'best');
    run(b, 40, 10_000);
    expect(b.tier).toBe(1);
    expect(best).toEqual([]);

    // Smooth: starts at tier 2, may step down, never steps up.
    const smooth: Tier[] = [];
    const s = new QualityGovernor((t) => smooth.push(t), 'smooth');
    expect(s.tier).toBe(2);
    run(s, 10, 30_000);
    expect(s.tier).toBe(2);
    run(s, 30, 2500);
    expect(s.tier).toBe(3);
    run(s, 10, 30_000);
    expect(s.tier).toBe(3);
  });

  it('quality_steps_up_on_a_60hz_screen', () => {
    // rAF on a 60 Hz panel never fires faster than 16.7 ms, however light the work: a smooth
    // 60 fps (with the odd late frame) must count as fast, or Auto never recovers from a hitch.
    const g = new QualityGovernor(() => {}, 'auto');
    run(g, 30, 2500); // launch hitch
    expect(g.tier).toBe(2);
    for (let i = 0; i < 700; i++) g.frame(i % 30 === 0 ? 33.4 : 16.7); // ~58 fps for ~12 s
    expect(g.tier).toBe(1);
  });

  it('quality_steps_up_despite_one_long_frame_a_second', () => {
    // A clock redrawing once a second costs one long frame on a slow GPU (the WebView re-blurs
    // the whole page). That is not sustained slowness: it must not hold Auto at tier 2 for good.
    const g = new QualityGovernor(() => {}, 'auto');
    run(g, 30, 2500);
    expect(g.tier).toBe(2);
    for (let i = 0; i < 720; i++) g.frame(i % 60 === 59 ? 50 : 16.7); // 12 s, one 50 ms frame a second
    expect(g.tier).toBe(1);
  });

  it('quality_backs_off_after_a_failed_step_up', () => {
    const g = new QualityGovernor(() => {}, 'auto');
    run(g, 30, 2500);
    run(g, 10, 10_500);
    expect(g.tier).toBe(1);
    run(g, 30, 2500); // tier 1 still too slow: down again
    expect(g.tier).toBe(2);
    run(g, 10, 10_500); // the next try waits longer
    expect(g.tier).toBe(2);
    run(g, 10, 10_000);
    expect(g.tier).toBe(1);
  });

  it('quality_resets_on_wallpaper_or_mode_change', () => {
    const tiers: Tier[] = [];
    const g = new QualityGovernor((t) => tiers.push(t), 'auto');
    run(g, 25, 4800); // aurora too heavy: down to 3
    expect(g.tier).toBe(3);
    g.reset(); // wallpaper changed
    expect(g.tier).toBe(1);
    expect(tiers).toEqual([2, 3, 1]);
    // Smoothing starts over too: one slow frame is not 2 s of slowness.
    g.frame(25);
    expect(g.tier).toBe(1);

    // A failed step-up's backoff is forgotten as well.
    const b = new QualityGovernor(() => {}, 'auto');
    run(b, 25, 2400); // → 2
    run(b, 10, 11_000); // → 1
    expect(b.tier).toBe(1);
    run(b, 25, 2400); // failed try → 2, wait doubles to 20 s
    expect(b.tier).toBe(2);
    b.reset();
    run(b, 25, 2400); // → 2 on the new wallpaper
    run(b, 10, 11_000); // back up after the plain 10 s again (not 20 s)
    expect(b.tier).toBe(1);

    // Mode change: Smooth starts at 2; back to Auto starts at 1.
    const m = new QualityGovernor(() => {}, 'auto');
    run(m, 25, 4800);
    m.setMode('smooth');
    expect(m.tier).toBe(2);
    m.setMode('auto');
    expect(m.tier).toBe(1);
    m.reset();
    expect(m.tier).toBe(1);
  });
});
