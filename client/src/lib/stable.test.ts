import { describe, expect, it } from 'vitest';
import type { Wallpaper } from './protocol';
import { deepEqual, keepEqual } from './stable';

const wall = (over: Partial<Wallpaper> = {}): Wallpaper => ({
  kind: 'live', live: 'aurora', album_look: 'drift', color: '#0b0b10', gradient: ['#101020', '#302050'], angle: 155, image: null,
  dim: 0.35, blur: 0, saturation: 1, parallax: true, ...over,
});

describe('stable snapshot values', () => {
  it('deep_equal_compares_values_not_identity', () => {
    expect(deepEqual(wall(), wall())).toBe(true);
    expect(deepEqual(wall(), wall({ live: 'orbs' }))).toBe(false);
    expect(deepEqual(wall(), wall({ gradient: ['#101020'] }))).toBe(false);
    expect(deepEqual({ a: 1 }, { a: 1, b: undefined })).toBe(false);
    expect(deepEqual([1, [2, 3]], [1, [2, 3]])).toBe(true);
    expect(deepEqual(null, {})).toBe(false);
  });

  it('second_identical_snapshot_keeps_the_wallpaper_object', () => {
    const keep = keepEqual<Wallpaper>();
    const first = keep(wall());
    // A navigation delivers the same wallpaper as a brand-new object.
    expect(keep(wall())).toBe(first);
    const changed = keep(wall({ live: 'orbs' }));
    expect(changed).not.toBe(first);
    expect(keep(wall({ live: 'orbs' }))).toBe(changed);
  });
});
