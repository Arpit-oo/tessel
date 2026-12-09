import { describe, expect, it } from 'vitest';
import { lifeWeeks, parseBirth } from './lifeweeks';

const at = (s: string) => parseBirth(s)!;

describe('life in weeks', () => {
  it('parses only real dates', () => {
    expect(parseBirth('2000-02-29')?.getDate()).toBe(29);
    expect(parseBirth('2001-02-29')).toBeNull();
    expect(parseBirth('2000-1-01')).toBeNull();
  });

  it('counts rows by birthday and weeks since it', () => {
    const b = at('1998-07-04');
    const r = lifeWeeks(b, 90, new Date(2020, 5, 20, 15, 0));
    expect(r.age).toBe(21);
    expect(r.week).toBe(50); // 352 days after the 21st birthday (leap year)
    expect(r.lived).toBe(21 * 52 + 50);
    expect(r.total).toBe(4680);
    expect(r.toBirthday).toBe(14);
  });

  it('starts a new row on the birthday itself', () => {
    const r = lifeWeeks(at('1998-07-04'), 90, new Date(2020, 6, 4, 0, 5));
    expect([r.age, r.week, r.toBirthday]).toEqual([22, 0, 0]);
  });

  it('caps the last days of a year at week 51 and handles leap birthdays', () => {
    expect(lifeWeeks(at('1998-07-04'), 90, new Date(2020, 6, 3)).week).toBe(51);
    const leap = lifeWeeks(at('2000-02-29'), 90, new Date(2001, 1, 28));
    expect([leap.age, leap.week]).toEqual([1, 0]);
  });

  it('is empty before birth and full past the end', () => {
    expect(lifeWeeks(at('2030-01-01'), 90, new Date(2026, 0, 1)).lived).toBe(0);
    expect(lifeWeeks(at('1900-01-01'), 10, new Date(2026, 0, 1)).share).toBe(1);
  });
});
