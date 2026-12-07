/** Vibration feedback. Off when `localStorage['tessel.haptics'] === 'off'`. */
const PATTERNS: Record<string, number | number[]> = {
  attention: [30, 60, 30],
  press: 10,
};

export function buzz(pattern: string): void {
  if (localStorage.getItem('tessel.haptics') === 'off') return;
  const p = PATTERNS[pattern];
  if (p != null && 'vibrate' in navigator) navigator.vibrate(p);
}
