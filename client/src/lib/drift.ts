/**
 * Keeps a looping CSS drift's place across a freeze. A frozen drift drops its animation (a paused
 * one stays a GPU layer, see Wallpaper.svelte), so on unfreeze it would restart from frame one and
 * the backdrop would jump. Instead it restarts with a negative animation-delay equal to how far it
 * had got, which puts it exactly where it was frozen.
 */
export interface DriftTiming {
  /** The animation's local time when frozen (ms), null if it had none. */
  localTime: number | null;
  /** Its current animation-delay (ms; negative after an earlier resume). */
  delay: number;
  /** One iteration (ms). */
  duration: number;
  /** `alternate` direction: a full cycle is two iterations. */
  alternate: boolean;
}

/** The animation-delay (ms, ≤ 0) that restarts the drift where it was. */
export function resumeDelay({ localTime, delay, duration, alternate }: DriftTiming): number {
  if (localTime == null || !(duration > 0)) return 0;
  const cycle = alternate ? duration * 2 : duration;
  const at = (((localTime - delay) % cycle) + cycle) % cycle;
  return at === 0 ? 0 : -Math.round(at);
}

/** Reads the drift (a looping CSS animation whose name ends in `drift`) on `el` or its ::before. */
export function driftTiming(el: Element): DriftTiming | null {
  const a = el
    .getAnimations({ subtree: true })
    .find((x) => (x as CSSAnimation).animationName?.endsWith('drift'));
  if (!a?.effect) return null;
  const t = a.effect.getTiming();
  const local = a.effect.getComputedTiming().localTime;
  return {
    localTime: local == null ? null : Number(local),
    delay: Number(t.delay ?? 0),
    duration: Number(t.duration) || 0,
    alternate: t.direction === 'alternate' || t.direction === 'alternate-reverse',
  };
}
