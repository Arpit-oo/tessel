import { describe, expect, it } from 'vitest';
import { catmullRom, hashNoise, orbOutline, ParticlePool, project, RowHistory, type Camera, type PathSink } from './geom';

function recorder() {
  const ops: (string | number)[][] = [];
  const sink: PathSink = {
    moveTo: (...a) => ops.push(['M', ...a]),
    lineTo: (...a) => ops.push(['L', ...a]),
    bezierCurveTo: (...a) => ops.push(['C', ...a]),
  };
  return { ops, sink };
}

describe('catmullRom', () => {
  it('passes through every point with one cubic per segment', () => {
    const { ops, sink } = recorder();
    const xs = [0, 10, 20, 30];
    const ys = [0, 5, -5, 0];
    catmullRom(sink, xs, ys, 4);
    expect(ops[0]).toEqual(['M', 0, 0]);
    expect(ops.length).toBe(4);
    ops.slice(1).forEach((op, i) => {
      expect(op[0]).toBe('C');
      expect(op.slice(5)).toEqual([xs[i + 1], ys[i + 1]]);
    });
  });

  it('a straight line stays straight (controls on the line)', () => {
    const { ops, sink } = recorder();
    catmullRom(sink, [0, 1, 2, 3], [0, 2, 4, 6], 4);
    for (const op of ops.slice(1)) {
      const [, c1x, c1y, c2x, c2y] = op as number[];
      expect(c1y).toBeCloseTo(c1x * 2);
      expect(c2y).toBeCloseTo(c2x * 2);
    }
  });

  it('closed curves wrap; join continues a path', () => {
    const { ops, sink } = recorder();
    catmullRom(sink, [0, 1, 0, -1], [1, 0, -1, 0], 4, true, true);
    expect(ops[0][0]).toBe('L');
    expect(ops.length).toBe(5); // 4 segments, back to the start
    expect(ops.at(-1)!.slice(5)).toEqual([0, 1]);
  });

  it('copes with 0 and 1 points', () => {
    const { ops, sink } = recorder();
    catmullRom(sink, [], [], 0);
    expect(ops).toEqual([]);
    catmullRom(sink, [3], [4], 1);
    expect(ops).toEqual([['M', 3, 4]]);
  });
});

describe('terrain projection', () => {
  const cam: Camera = { cx: 400, horizon: 200, f: 300, height: 1 };
  const P = new Float32Array(2);

  it('the ground at infinity meets the horizon', () => {
    project(cam, 5, 0, 1e6, P);
    expect(P[0]).toBeCloseTo(400, 1);
    expect(P[1]).toBeCloseTo(200, 1);
  });

  it('nearer is lower and wider; eye height sits on the horizon', () => {
    project(cam, 1, 0, 2, P);
    const near = [P[0], P[1]];
    project(cam, 1, 0, 4, P);
    expect(near[1]).toBeGreaterThan(P[1]);
    expect(near[0] - 400).toBeCloseTo((P[0] - 400) * 2);
    project(cam, 0, 1, 3, P);
    expect(P[1]).toBeCloseTo(200);
    project(cam, 0, 2, 3, P); // above the eye: above the horizon
    expect(P[1]).toBeLessThan(200);
  });

  it('never divides by zero behind the eye', () => {
    project(cam, 1, 0, -5, P);
    expect(Number.isFinite(P[0]) && Number.isFinite(P[1])).toBe(true);
  });
});

describe('RowHistory', () => {
  it('keeps the newest rows, newest first, in place', () => {
    const h = new RowHistory(3, 2);
    expect(h.count).toBe(0);
    for (let i = 1; i <= 5; i++) h.push().fill(i);
    expect(h.count).toBe(3);
    expect(h.row(0)[0]).toBe(5);
    expect(h.row(1)[0]).toBe(4);
    expect(h.row(2)[0]).toBe(3);
    expect(h.row(10)[0]).toBe(3); // older than stored: the oldest
    const before = h.rows.slice();
    h.push();
    expect(h.rows).toEqual(before); // reused, never reallocated
    h.clear();
    expect(h.count).toBe(0);
  });
});

describe('ParticlePool', () => {
  it('never holds more than its cap', () => {
    const p = new ParticlePool(300);
    let ok = 0;
    for (let i = 0; i < 1000; i++) if (p.spawn(0, 0, 0, 0, 1000, 1, 0)) ok++;
    expect(ok).toBe(300);
    expect(p.count).toBe(300);
    p.cap = 150; // lower tier
    p.step(1);
    expect(p.count).toBe(150);
    expect(p.spawn(0, 0, 0, 0, 1, 1, 0)).toBe(false);
  });

  it('moves, damps and removes the dead', () => {
    const p = new ParticlePool(10);
    p.spawn(0, 0, 1, 0, 100, 1, 3);
    p.spawn(0, 0, 0, 1, 1000, 1, 7);
    p.step(50, 0);
    expect(p.count).toBe(2);
    p.step(60, 0);
    expect(p.count).toBe(1);
    expect(p.tone[0]).toBe(7); // the survivor was swapped into slot 0
    expect(p.y[0]).toBeCloseTo(110);
    const v0 = p.vy[0];
    p.step(500, 1);
    expect(p.count).toBe(1);
    expect(p.vy[0]).toBeCloseTo(v0 * Math.exp(-0.5));
  });
});

describe('orbOutline', () => {
  const spec = new Float32Array(48);

  it('a silent orb is round-ish at the base radius', () => {
    const out = orbOutline(new Float32Array(72), 100, 0, 0, 0, 0, spec);
    for (const r of out) expect(Math.abs(r - 100)).toBeLessThan(6);
  });

  it('bass swells it and it stays positive and smooth', () => {
    spec.fill(1);
    const loud = orbOutline(new Float32Array(72), 100, 1234, 1, 1, 1, spec);
    const quiet = orbOutline(new Float32Array(72), 100, 1234, 0, 0, 0, new Float32Array(48));
    const mean = (a: Float32Array) => a.reduce((s, v) => s + v, 0) / a.length;
    expect(mean(loud)).toBeGreaterThan(mean(quiet) * 1.2);
    for (let i = 0; i < 72; i++) {
      expect(loud[i]).toBeGreaterThan(0);
      expect(Math.abs(loud[i] - loud[(i + 1) % 72])).toBeLessThan(12);
    }
  });
});

describe('hashNoise', () => {
  it('is deterministic and in -1..1', () => {
    expect(hashNoise(42)).toBe(hashNoise(42));
    let lo = 1;
    let hi = -1;
    for (let i = 0; i < 1000; i++) {
      const v = hashNoise(i);
      lo = Math.min(lo, v);
      hi = Math.max(hi, v);
    }
    expect(lo).toBeGreaterThanOrEqual(-1);
    expect(hi).toBeLessThanOrEqual(1);
    expect(hi - lo).toBeGreaterThan(1.5);
  });
});
