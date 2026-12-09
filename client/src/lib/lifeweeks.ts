/**
 * "Your life in weeks": one row per year of age, 52 weeks per row. The current week is
 * (age, weeks since the last birthday, capped at 51), so every birthday starts a fresh row.
 */
export interface LifeWeeks {
  /** Completed years. */
  age: number;
  /** Week of the current year of age, 0..51. */
  week: number;
  /** Weeks lived: age × 52 + week. */
  lived: number;
  total: number;
  /** Share of `total` lived, 0..1. */
  share: number;
  /** Days until the next birthday (0 on the day). */
  toBirthday: number;
}

/** `birth` as `YYYY-MM-DD` → local date, or null if it isn't a real date. */
export function parseBirth(birth: string): Date | null {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(birth);
  if (!m) return null;
  const [y, mo, d] = [+m[1], +m[2] - 1, +m[3]];
  const date = new Date(y, mo, d);
  return date.getFullYear() === y && date.getMonth() === mo && date.getDate() === d ? date : null;
}

/** Birthday in year `y` (29 Feb falls on 28 Feb in other years). */
function birthdayIn(b: Date, y: number): Date {
  const d = new Date(y, b.getMonth(), b.getDate());
  return d.getMonth() === b.getMonth() ? d : new Date(y, b.getMonth() + 1, 0);
}

const DAY = 86_400_000;
/** Whole local days from `a` to `b` (DST-safe). */
const days = (a: Date, b: Date) =>
  Math.round((Date.UTC(b.getFullYear(), b.getMonth(), b.getDate()) - Date.UTC(a.getFullYear(), a.getMonth(), a.getDate())) / DAY);

export function lifeWeeks(birth: Date, years: number, now: Date): LifeWeeks {
  const total = Math.max(1, years) * 52;
  if (now < birth) return { age: 0, week: 0, lived: 0, total, share: 0, toBirthday: days(now, birth) };
  let last = birthdayIn(birth, now.getFullYear());
  if (last > now && days(now, last) > 0) last = birthdayIn(birth, now.getFullYear() - 1);
  const age = last.getFullYear() - birth.getFullYear();
  const week = Math.min(51, Math.floor(days(last, now) / 7));
  const lived = Math.min(total, age * 52 + week);
  const next = birthdayIn(birth, last.getFullYear() + 1);
  const toBirthday = days(last, now) === 0 ? 0 : days(now, next);
  return { age, week, lived, total, share: lived / total, toBirthday };
}
