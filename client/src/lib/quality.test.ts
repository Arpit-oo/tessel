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
});
