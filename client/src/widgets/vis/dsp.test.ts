import { describe, expect, it } from 'vitest';
import { BANDS, BeatDetector, ease, idleBands, isQuiet, meanOf, PeakHold, resample, sampleAt, smoothInto, split3, synthBands } from './dsp';

describe('smoothInto (shared attack/release)', () => {
  it('rises much faster than it falls', () => {
    const up = new Float32Array(1);
    smoothInto(up, [1], 30);
    const down = new Float32Array([1]);
    smoothInto(down, [0], 30);
    expect(up[0]).toBeGreaterThan(0.6); // most of the way up in one frame
    expect(1 - down[0]).toBeLessThan(0.25); // barely down
  });

  it('is frame-rate independent', () => {
    const a = new Float32Array(1);
    const b = new Float32Array(1);
    for (let i = 0; i < 2; i++) smoothInto(a, [1], 16);
    smoothInto(b, [1], 32);
    expect(a[0]).toBeCloseTo(b[0], 5);
  });

  it('reports the remaining distance and settles', () => {
    const l = new Float32Array(4);
    const t = [0.5, 0.2, 0.9, 0];
    expect(smoothInto(l, t, 16)).toBeGreaterThan(0);
    let rest = 1;
    for (let i = 0; i < 200; i++) rest = smoothInto(l, t, 16);
    expect(rest).toBeLessThan(1e-3);
    expect(Array.from(l)).toEqual(t.map((v) => expect.closeTo(v, 2)));
  });

  it('ease follows the same rule for one value', () => {
    expect(ease(0, 1, 30)).toBeGreaterThan(0.6);
    expect(ease(1, 0, 30)).toBeGreaterThan(0.75);
  });
});

describe('PeakHold', () => {
  it('jumps up, holds, then falls faster and faster', () => {
    const p = new PeakHold(1, 400, 2.6e-6);
    p.update([0.8], 16);
    expect(p.value[0]).toBeCloseTo(0.8);
    for (let t = 0; t < 380; t += 20) p.update([0], 20);
    expect(p.value[0]).toBeCloseTo(0.8); // still holding
    const drops: number[] = [];
    let last = p.value[0];
    for (let i = 0; i < 20; i++) {
      p.update([0], 20);
      drops.push(last - p.value[0]);
      last = p.value[0];
    }
    expect(drops.at(-1)!).toBeGreaterThan(drops[2]); // accelerating
  });

  it('never falls below the level and re-arms on a new high', () => {
    const p = new PeakHold(1, 0);
    p.update([0.9], 16);
    for (let i = 0; i < 200; i++) p.update([0.3], 16);
    expect(p.value[0]).toBeCloseTo(0.3);
    p.update([0.95], 16);
    expect(p.value[0]).toBeCloseTo(0.95);
  });
});

describe('BeatDetector', () => {
  const run = (energy: (t: number) => number, ms: number, dt = 16) => {
    const d = new BeatDetector();
    const hits: number[] = [];
    for (let t = 0; t < ms; t += dt) if (d.update(energy(t), dt) > 0) hits.push(t);
    return hits;
  };

  it('finds kicks at the tempo', () => {
    // 120 bpm: a kick every 500 ms, decaying fast, on a steady bed.
    const hits = run((t) => 0.25 + 0.6 * Math.exp(-((t % 500) / 60)), 6000);
    expect(hits.length).toBeGreaterThanOrEqual(10);
    expect(hits.length).toBeLessThanOrEqual(13);
    const gaps = hits.slice(1).map((h, i) => h - hits[i]);
    for (const g of gaps.slice(2)) expect(Math.abs(g - 500)).toBeLessThan(40);
  });

  it('stays quiet on steady sound and on silence', () => {
    expect(run(() => 0.5, 5000).length).toBeLessThanOrEqual(1); // at most the very start
    expect(run(() => 0, 5000)).toEqual([]);
    expect(run((t) => 0.05 + 0.04 * Math.sin(t / 50), 5000)).toEqual([]); // under the floor
  });

  it('respects the cooldown', () => {
    // A frantic flicker every 64 ms still yields at most one beat per cooldown.
    const hits = run((t) => (Math.floor(t / 32) % 2 ? 0.9 : 0.2), 3000);
    const gaps = hits.slice(1).map((h, i) => h - hits[i]);
    for (const g of gaps) expect(g).toBeGreaterThanOrEqual(190);
  });

  it('beat strength is in 0..1', () => {
    const d = new BeatDetector();
    let s = 0;
    for (let t = 0; t < 2000; t += 16) s = Math.max(s, d.update(t % 500 < 20 ? 1 : 0.2, 16));
    expect(s).toBeGreaterThan(0);
    expect(s).toBeLessThanOrEqual(1);
  });
});

describe('resampling and helpers', () => {
  it('area-averages down', () => {
    const src = Float32Array.from({ length: 48 }, (_, i) => i);
    const out = resample(src, new Float32Array(24));
    expect(out[0]).toBeCloseTo(0.5);
    expect(out[23]).toBeCloseTo(46.5);
    const odd = resample(src, new Float32Array(32)); // 1.5 bands each
    expect(odd[0]).toBeCloseTo((0 + 0.5) / 1.5);
    expect(meanOf(odd, 0, 32)).toBeCloseTo(meanOf(src, 0, 48), 4);
  });

  it('interpolates up and copies at equal size', () => {
    const out = resample([0, 1], new Float32Array(5));
    expect(Array.from(out)).toEqual([0, 0.25, 0.5, 0.75, 1]);
    expect(Array.from(resample([3, 4], new Float32Array(2)))).toEqual([3, 4]);
  });

  it('sampleAt clamps and interpolates', () => {
    expect(sampleAt([0, 10], 0.5)).toBeCloseTo(5);
    expect(sampleAt([0, 10], -1)).toBe(0);
    expect(sampleAt([0, 10], 2)).toBe(10);
  });

  it('split3 averages bass, mids and treble', () => {
    const l = new Float32Array(BANDS);
    l.fill(1, 0, 8);
    const out = split3(l, new Float32Array(3));
    expect(Array.from(out)).toEqual([1, 0, 0]);
  });
});

describe('synthetic spectra', () => {
  it('idle is calm, alive and never silent', () => {
    const a = idleBands(0, new Float32Array(BANDS));
    const b = idleBands(1500, new Float32Array(BANDS));
    expect(Math.max(...a)).toBeLessThan(0.25);
    expect(Math.min(...a)).toBeGreaterThan(0.01);
    expect(isQuiet(a)).toBe(false);
    expect(Array.from(a)).not.toEqual(Array.from(b));
  });

  it('the preview song has a kick the beat detector finds', () => {
    const bands = new Float32Array(BANDS);
    const d = new BeatDetector();
    let beats = 0;
    for (let t = 0; t < 8000; t += 33) {
      synthBands(t, bands);
      for (const v of bands) {
        expect(v).toBeGreaterThanOrEqual(0);
        expect(v).toBeLessThanOrEqual(1);
      }
      if (d.update(meanOf(bands, 0, 7), 33) > 0) beats++;
    }
    // 124 bpm for 8 s ≈ 16 kicks.
    expect(beats).toBeGreaterThanOrEqual(12);
    expect(beats).toBeLessThanOrEqual(18);
  });

  it('isQuiet', () => {
    expect(isQuiet(new Float32Array(48))).toBe(true);
    expect(isQuiet([0, 0.5])).toBe(false);
  });
});
