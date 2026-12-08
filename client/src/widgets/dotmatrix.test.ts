import { describe, expect, it } from 'vitest';
import {
  clockFrame,
  DotEngine,
  FONT,
  fitPitch,
  frameText,
  FrameBuilder,
  MINI,
  pickFrame,
  timerFrame,
  TRANSITION_MS,
  textWidth,
  type Frame,
} from './DotMatrix';

/** Lit dots of a frame as text rows (`#` lit, `+` partly lit, `.` off). */
function show(f: Frame): string[] {
  const out: string[] = [];
  for (let y = 0; y < f.rows; y++) {
    let r = '';
    for (let x = 0; x < f.cols; x++) {
      const v = f.level[y * f.cols + x];
      r += v >= 1 ? '#' : v > 0 ? '+' : '.';
    }
    out.push(r);
  }
  return out;
}

describe('dot-matrix font', () => {
  it('glyphs_cover_digits_colon_letters', () => {
    for (const ch of '0123456789:ABCDEFGHIJKLMNOPQRSTUVWXYZ -') {
      const g = FONT.glyphs[ch];
      expect(g, `glyph ${JSON.stringify(ch)}`).toBeDefined();
      expect(g.rows).toHaveLength(FONT.h);
      // Every row fits the glyph's width; every non-blank glyph lights something.
      for (const r of g.rows) expect(r >> g.w).toBe(0);
      if (ch !== ' ') expect(g.rows.some((r) => r !== 0)).toBe(true);
    }
    // Digits and letters are 5 wide, the colon one dot.
    expect(FONT.glyphs['8'].w).toBe(5);
    expect(FONT.glyphs.Q.w).toBe(5);
    expect(FONT.glyphs[':'].w).toBe(1);
    // No two digits look alike.
    const shapes = new Set([...'0123456789'].map((d) => FONT.glyphs[d].rows.join()));
    expect(shapes.size).toBe(10);
    // The small font has AM/PM.
    for (const ch of 'APM') expect(MINI.glyphs[ch].rows).toHaveLength(MINI.h);
    // Lower case reads as upper case; unknown characters are blank, never a crash.
    expect(textWidth('am', FONT)).toBe(textWidth('AM', FONT));
    expect(textWidth('12:34', FONT)).toBe(5 + 1 + 5 + 1 + 1 + 1 + 5 + 1 + 5);
    expect(() => frameText('€?', FONT)).not.toThrow();
  });

  it('draws_a_glyph_dot_for_dot', () => {
    expect(show(frameText('1', FONT))).toEqual([
      '..#..',
      '.##..',
      '..#..',
      '..#..',
      '..#..',
      '..#..',
      '.###.',
    ]);
  });
});

describe('clock and timer frames', () => {
  it('clock_row_and_stack_layouts', () => {
    const t = { h: 9, m: 5, s: 30 };
    const row = clockFrame(t, { seconds: false, h24: true, shape: 'row' });
    // HH:MM, a blank row, then the seconds bar.
    expect(row.cols).toBe(25);
    expect(row.rows).toBe(9);
    // 30 s of 60 → half the bar lit (dimmer than the digits).
    const bar = row.level.slice(8 * 25, 9 * 25);
    const lit = [...bar].filter((v) => v > 0).length;
    expect(lit).toBeGreaterThanOrEqual(12);
    expect(lit).toBeLessThanOrEqual(13);
    expect(Math.max(...bar)).toBeLessThan(1);
    // 24-hour keeps the leading zero.
    expect(show(row).slice(0, 7).map((r) => r.slice(0, 5))).toEqual(show(frameText('0', FONT)));
    // Seconds as digits: HH:MM:SS, no bar.
    const secs = clockFrame(t, { seconds: true, h24: true, shape: 'row' });
    expect([secs.cols, secs.rows]).toEqual([39, 7]);
    // Stacked: HH over MM.
    const stack = clockFrame(t, { seconds: false, h24: true, shape: 'stack' });
    expect(stack.cols).toBe(11);
    expect(stack.rows).toBe(7 + 2 + 7 + 1 + 1);
    // 12-hour: no leading zero, AM/PM in the small font beside the time.
    const pm = clockFrame({ h: 21, m: 5, s: 0 }, { seconds: false, h24: false, shape: 'row' });
    expect(pm.cols).toBe(25 + 1 + textWidth('PM', MINI));
    expect(show(pm)[0].slice(0, 5)).toBe('.....');
  });

  it('pick_frame_takes_the_biggest_dots', () => {
    const row = clockFrame({ h: 12, m: 0, s: 0 }, { seconds: false, h24: true, shape: 'row' });
    const stack = clockFrame({ h: 12, m: 0, s: 0 }, { seconds: false, h24: true, shape: 'stack' });
    expect(pickFrame([row, stack], 400, 160)).toBe(row);
    expect(pickFrame([row, stack], 160, 320)).toBe(stack);
    expect(fitPitch(25, 9, 270, 1000)).toBeCloseTo(10);
  });

  it('timer_frame_keeps_its_width', () => {
    // 10:00 and 9:59 are the same width, so the dots don't jump when a digit goes.
    const a = timerFrame({ mode: 'countdown', remaining_s: 600, total_s: 1500, running: true, elapsed_s: 0 }, { shape: 'row' });
    const b = timerFrame({ mode: 'countdown', remaining_s: 599, total_s: 1500, running: true, elapsed_s: 0 }, { shape: 'row' });
    expect(a.cols).toBe(b.cols);
    // An hour or more shows H:MM:SS.
    const long = timerFrame({ mode: 'stopwatch', remaining_s: 0, total_s: 0, running: true, elapsed_s: 3725 }, { shape: 'row' });
    expect(long.cols).toBe(textWidth('1:02:05', FONT));
    // Dimmed (the finish flash): the readout is lit at that level.
    const dim = timerFrame({ mode: 'countdown', remaining_s: 0, total_s: 60, running: false, elapsed_s: 0 }, { shape: 'row', level: 0.2 });
    expect(Math.max(...dim.level)).toBeCloseTo(0.2);
  });
});

describe('dot engine', () => {
  function rig() {
    let t = 0;
    const queue: (() => void)[] = [];
    const paints: Float32Array[] = [];
    const engine = new DotEngine({
      paint: (levels) => paints.push(levels.slice()),
      schedule: (cb) => { queue.push(cb); },
      now: () => t,
    });
    /** Run scheduled frames every 16 ms until none is left; returns how many ran. */
    const run = () => {
      let n = 0;
      while (queue.length) {
        t += 16;
        n++;
        queue.shift()!();
      }
      return n;
    };
    return { engine, paints, run, pending: () => queue.length };
  }
  const f = (s: string) => frameText(s, FONT);

  it('redraw_only_on_change', () => {
    const { engine, paints, run, pending } = rig();
    engine.set(f('12'));
    expect(paints).toHaveLength(1); // first frame: drawn at once, no fade-in
    expect(pending()).toBe(0);

    engine.set(f('12'));
    engine.set(f('12'));
    expect(paints).toHaveLength(1); // same dots: nothing drawn, nothing scheduled
    expect(pending()).toBe(0);

    engine.set(f('13'));
    expect(pending()).toBe(1);
    const frames = run();
    // The change animates for at most TRANSITION_MS, then the loop stops by itself.
    expect(frames * 16).toBeLessThanOrEqual(TRANSITION_MS + 32);
    expect(paints.length).toBeGreaterThan(2);
    expect(pending()).toBe(0);
    // It ends exactly on the new frame.
    expect([...paints.at(-1)!]).toEqual([...f('13').level]);
    // Mid-way some dots were between off and on (a fade, not a jump).
    expect(paints.slice(1, -1).some((p) => p.some((v) => v > 0 && v < 1))).toBe(true);
  });

  it('dot_by_dot_order', () => {
    const { engine, paints, run } = rig();
    engine.set(f(' '));
    engine.set(f('8'));
    run();
    // Early on, the top of the glyph is further along than the bottom.
    const early = paints[2];
    const top = early.slice(0, 5).reduce((a, b) => a + b, 0) / 3;
    const bottom = early.slice(6 * 5, 7 * 5).reduce((a, b) => a + b, 0) / 3;
    expect(top).toBeGreaterThan(bottom);
  });

  it('size_change_snaps_and_repaint_draws_once', () => {
    const { engine, paints, pending } = rig();
    engine.set(f('1'));
    engine.set(f('12')); // other size (a layout switch): no fade between unrelated grids
    expect(paints).toHaveLength(2);
    expect(pending()).toBe(0);
    engine.repaint(); // resize / colours: same dots, drawn again once
    expect(paints).toHaveLength(3);
  });

  it('builder_clips_outside_dots', () => {
    const b = new FrameBuilder(3, 2);
    b.dot(5, 5, 1);
    b.dot(-1, 0, 1);
    b.dot(1, 1, 0.5);
    expect(show(b.build())).toEqual(['...', '.+.']);
  });
});
