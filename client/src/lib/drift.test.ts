import { describe, expect, it } from 'vitest';
import { resumeDelay } from './drift';

describe('drift resume', () => {
  it('resumes_where_the_drift_was_frozen', () => {
    // 72 s loop, 30 s in: restart 30 s into the loop (a negative delay).
    expect(resumeDelay({ localTime: 30_000, delay: 0, duration: 72_000, alternate: false })).toBe(-30_000);
    // Already resumed once at -30 s, then ran 50 s more: 80 s in → 8 s into the next loop.
    expect(resumeDelay({ localTime: 50_000, delay: -30_000, duration: 72_000, alternate: false })).toBe(-8_000);
  });

  it('keeps_the_direction_of_an_alternating_drift', () => {
    // 38 s alternate: 50 s in is 12 s into the backward leg; the delay keeps the whole 76 s cycle.
    expect(resumeDelay({ localTime: 50_000, delay: 0, duration: 38_000, alternate: true })).toBe(-50_000);
    expect(resumeDelay({ localTime: 80_000, delay: 0, duration: 38_000, alternate: true })).toBe(-4_000);
  });

  it('starts_from_the_top_without_a_usable_timing', () => {
    expect(resumeDelay({ localTime: null, delay: 0, duration: 72_000, alternate: false })).toBe(0);
    expect(resumeDelay({ localTime: 10, delay: 0, duration: 0, alternate: false })).toBe(0);
  });
});
