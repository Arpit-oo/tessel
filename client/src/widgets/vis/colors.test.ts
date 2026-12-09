import { describe, expect, it } from 'vitest';
import { hsl, luminance, parseColor, visPalette, type RGB } from './colors';

const DARK_TEXT: RGB = [28, 35, 51];
const LIGHT_TEXT: RGB = [243, 243, 246];
const MUTED: RGB = [128, 128, 128];

describe('parseColor', () => {
  it('reads hex and rgb(a)', () => {
    expect(parseColor('#fff')).toEqual([255, 255, 255]);
    expect(parseColor('#7c5cff')).toEqual([124, 92, 255]);
    expect(parseColor('#7c5cff80')).toEqual([124, 92, 255]);
    expect(parseColor('rgba(1,2,3,0.5)')).toEqual([1, 2, 3]);
    expect(parseColor('rgb(10 20 30)')).toEqual([10, 20, 30]);
    expect(parseColor('nope')).toBeNull();
    expect(parseColor(null)).toBeNull();
  });
});

describe('hsl', () => {
  it('converts primaries', () => {
    expect(hsl(0, 1, 0.5)).toEqual([255, 0, 0]);
    expect(hsl(120, 1, 0.5)).toEqual([0, 255, 0]);
    expect(hsl(240, 1, 0.5)).toEqual([0, 0, 255]);
  });
});

describe('visPalette', () => {
  it('dark cards keep the accent and brighten the highlight', () => {
    const p = visPalette({ accent: [124, 92, 255], text: LIGHT_TEXT, muted: MUTED, mode: 'accent' });
    expect(p.light).toBe(false);
    expect(p.base).toEqual([124, 92, 255]);
    expect(luminance(p.hi)).toBeGreaterThan(luminance(p.base));
    expect(p.uniform).toBe(true);
    expect(p.bands).toHaveLength(48);
  });

  it('light cards: a pale accent is pulled toward the ink so it reads', () => {
    const p = visPalette({ accent: [250, 220, 120], text: DARK_TEXT, muted: MUTED, mode: 'accent' });
    expect(p.light).toBe(true);
    expect(luminance(p.base)).toBeLessThanOrEqual(0.3);
    // The highlight is darker, never white (white vanishes on paper).
    expect(luminance(p.hi)).toBeLessThan(luminance(p.base));
  });

  it('candy ink: a dark ink on a light card stays as is', () => {
    const ink: RGB = [34, 16, 26];
    const p = visPalette({ accent: ink, text: ink, muted: MUTED, mode: 'accent' });
    expect(p.light).toBe(true);
    expect(p.base).toEqual(ink);
  });

  it('rainbow sweeps hues; deeper on light cards', () => {
    const dark = visPalette({ accent: [124, 92, 255], text: LIGHT_TEXT, muted: MUTED, mode: 'rainbow' });
    const light = visPalette({ accent: [124, 92, 255], text: DARK_TEXT, muted: MUTED, mode: 'rainbow' });
    expect(dark.uniform).toBe(false);
    expect(new Set(dark.bands.map((c) => c.join())).size).toBeGreaterThan(30);
    const avg = (p: typeof dark) => p.bands.reduce((s, c) => s + luminance(c), 0) / p.bands.length;
    expect(avg(light)).toBeLessThan(avg(dark));
  });

  it('palette mode blends the album colours and falls back to the accent', () => {
    const p = visPalette({ accent: [124, 92, 255], text: LIGHT_TEXT, muted: MUTED, mode: 'palette', palette: ['#ff0000', '#0000ff'] });
    expect(p.uniform).toBe(false);
    expect(p.bands[0]).toEqual([255, 0, 0]);
    expect(p.bands[47][2]).toBeGreaterThan(200);
    const none = visPalette({ accent: [124, 92, 255], text: LIGHT_TEXT, muted: MUTED, mode: 'palette', palette: null });
    expect(none.uniform).toBe(true);
    // A near-black album colour is lifted on a dark card.
    const black = visPalette({ accent: [124, 92, 255], text: LIGHT_TEXT, muted: MUTED, mode: 'palette', palette: ['#050505'] });
    expect(luminance(black.bands[0])).toBeGreaterThanOrEqual(0.12);
  });
});
