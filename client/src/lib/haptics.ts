/**
 * Vibration feedback. Off when `localStorage['tessel.haptics'] === 'off'`. In the browser:
 * `navigator.vibrate`. In the Tessel app: the native haptics plugin, which takes one duration, so
 * on/off patterns are played as timed pulses.
 */
import { isApp } from './host';

const PATTERNS: Record<string, number | number[]> = {
  attention: [30, 60, 30],
  press: 10,
  /** Edit mode: a dragged card snapped to a new cell. */
  tick: 5,
  /** A timer reached zero. */
  finish: [180, 90, 180, 90, 420],
};

/** A vibrate pattern (`ms` or `[on, off, on, …]`) → pulses `{ at, ms }` from its start. */
export function pulses(p: number | number[]): { at: number; ms: number }[] {
  const seq = typeof p === 'number' ? [p] : p;
  const out: { at: number; ms: number }[] = [];
  let at = 0;
  seq.forEach((ms, i) => {
    if (i % 2 === 0 && ms > 0) out.push({ at, ms });
    at += Math.max(0, ms);
  });
  return out;
}

let plugin: Promise<typeof import('@tauri-apps/plugin-haptics')> | null = null;

function nativeVibrate(p: number | number[]): void {
  plugin ??= import('@tauri-apps/plugin-haptics');
  void plugin
    .then(({ vibrate }) => {
      for (const { at, ms } of pulses(p)) {
        const go = () => void vibrate(ms).catch(() => {});
        if (at === 0) go();
        else setTimeout(go, at);
      }
    })
    .catch(() => { plugin = null; });
}

/** The app's tick is the platform's selection click (crisper than a 5 ms buzz on a weak motor). */
function nativeTick(): void {
  plugin ??= import('@tauri-apps/plugin-haptics');
  void plugin
    .then(({ selectionFeedback, vibrate }) => selectionFeedback().catch(() => vibrate(5)).catch(() => {}))
    .catch(() => { plugin = null; });
}

export function buzz(pattern: string): void {
  if (localStorage.getItem('tessel.haptics') === 'off') return;
  const p = PATTERNS[pattern];
  if (p == null) return;
  if (isApp()) {
    if (pattern === 'tick') nativeTick();
    else nativeVibrate(p);
  }
  else if ('vibrate' in navigator) navigator.vibrate(p);
}
