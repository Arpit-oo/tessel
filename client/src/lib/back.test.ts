import { describe, expect, it } from 'vitest';
import { createBackStack } from './back';

/** A fake history: push adds an entry; back() pops one and fires popstate later (as browsers do). */
function fakeEnv() {
  let depth = 0;
  let listener: (() => void) | null = null;
  const queued: (() => void)[] = [];
  return {
    env: {
      push: () => { depth++; },
      back: () => { queued.push(() => { depth--; listener?.(); }); },
      listen: (cb: () => void) => { listener = cb; },
    },
    /** The user presses Android Back. */
    press: () => { depth--; listener?.(); },
    flush: () => { while (queued.length) queued.shift()!(); },
    depth: () => depth,
  };
}

describe('back stack', () => {
  it('back_closes_only_the_top_sheet', () => {
    const f = fakeEnv();
    const s = createBackStack(f.env);
    const closed: string[] = [];
    s.push(() => closed.push('editor'));
    s.push(() => closed.push('confirm'));
    f.press();
    expect(closed).toEqual(['confirm']);
    f.press();
    expect(closed).toEqual(['confirm', 'editor']);
    expect(f.depth()).toBe(0);
  });

  it('closing_by_hand_drops_the_entry_without_closing_another_sheet', () => {
    const f = fakeEnv();
    const s = createBackStack(f.env);
    const closed: string[] = [];
    s.push(() => closed.push('editor'));
    const dispose = s.push(() => closed.push('confirm'));
    dispose(); // the confirm closed with its own button
    f.flush(); // the history.back() it made fires popstate
    expect(closed).toEqual([]);
    expect(f.depth()).toBe(1);
    f.press();
    expect(closed).toEqual(['editor']);
  });

  it('dispose_after_back_is_a_no_op', () => {
    const f = fakeEnv();
    const s = createBackStack(f.env);
    let n = 0;
    const dispose = s.push(() => n++);
    f.press();
    dispose();
    f.flush();
    expect(n).toBe(1);
    expect(f.depth()).toBe(0);
  });
});
