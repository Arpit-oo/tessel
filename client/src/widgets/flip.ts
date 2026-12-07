/** Split-flap clock digits. Pure: the component feeds it host time (local clock + snapshot offset). */
export interface FlipOpts { seconds: boolean; h24: boolean }

const two = (n: number) => String(n).padStart(2, '0');

/**
 * One character per flap: `HHMM` or `HHMMSS`, in local time. 12-hour mode reads 12 for midnight and
 * noon and shows a leading hour zero as a blank flap (`' '`), like a real split-flap board.
 */
export function digitsFor(date: Date, o: FlipOpts): string[] {
  let h = date.getHours();
  let hh = two(h);
  if (!o.h24) {
    h = h % 12 || 12;
    hh = h < 10 ? ` ${h}` : String(h);
  }
  const out = hh + two(date.getMinutes()) + (o.seconds ? two(date.getSeconds()) : '');
  return [...out];
}

export function meridiem(date: Date): 'AM' | 'PM' {
  return date.getHours() < 12 ? 'AM' : 'PM';
}
