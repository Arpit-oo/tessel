import { describe, expect, it } from 'vitest';
import { scrimGuard } from './scrim';

const scrim = {};
const card = {};
const ev = (target: object) => ({ target, currentTarget: scrim });

describe('scrimGuard', () => {
  it('closes_on_a_press_that_starts_and_ends_on_the_scrim', () => {
    const g = scrimGuard();
    g.down(ev(scrim));
    expect(g.click(ev(scrim))).toBe(true);
  });

  it('ignores_the_ghost_click_of_the_tap_that_opened_the_sheet', () => {
    // A tap on a card opens the sheet on pointerup; the click of that same tap then lands on the
    // freshly mounted scrim without any pointerdown on it.
    const g = scrimGuard();
    expect(g.click(ev(scrim))).toBe(false);
  });

  it('ignores_a_drag_from_inside_the_sheet_released_on_the_scrim', () => {
    const g = scrimGuard();
    g.down(ev(card));
    expect(g.click(ev(scrim))).toBe(false);
    // and the next real scrim tap still closes
    g.down(ev(scrim));
    expect(g.click(ev(scrim))).toBe(true);
  });
});
