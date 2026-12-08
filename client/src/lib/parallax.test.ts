import { describe, expect, it } from 'vitest';
import { tiltOffset } from './parallax';

const rest = { beta: 40, gamma: 0 };

describe('tilt parallax', () => {
  it('moves_against_the_tilt_and_caps', () => {
    const still = tiltOffset({ beta: 40, gamma: 0 }, rest, 0, 12);
    expect(still.x).toBeCloseTo(0);
    expect(still.y).toBeCloseTo(0);
    const right = tiltOffset({ beta: 40, gamma: 9 }, rest, 0, 12);
    expect(right.x).toBeCloseTo(-6);
    // Never past the cap, however far it's tilted.
    const far = tiltOffset({ beta: 140, gamma: 90 }, rest, 0, 12);
    expect(Math.abs(far.x)).toBeLessThanOrEqual(12);
    expect(Math.abs(far.y)).toBeLessThanOrEqual(12);
  });

  it('follows_screen_rotation', () => {
    // Landscape (90°): tilting the device's long edge (beta) moves the layer sideways.
    const o = tiltOffset({ beta: 49, gamma: 0 }, rest, 90, 12);
    expect(o.x).toBeCloseTo(-6);
    expect(o.y).toBeCloseTo(0);
  });
});
