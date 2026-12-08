/**
 * Quality tiers for the look (spec §8). Whatever animates the wallpaper (the live shader loop,
 * or a frame probe while album art / the classic backdrop drift) reports every frame's duration; the governor smooths it and moves between tiers:
 *   1 — full: live shader at 30 fps + full glass blur
 *   2 — shader at half resolution and 15 fps, glass blur halved
 *   3 — wallpaper frozen to one still frame behind full glass
 * It steps down after the frame time has stayed above 20 ms for 2 s, and (Auto only) back up
 * after 10 s under 18.5 ms (a steady 60 Hz). A step up that fails again doubles the wait before the next try, so a
 * device right at the edge doesn't stutter every 12 s.
 */

export type Tier = 1 | 2 | 3;
/** Customise → Performance: Auto, Best looks (pinned to tier 1), Smooth (tier 2 or lower). */
export type PerfMode = 'auto' | 'best' | 'smooth';

const SLOW_MS = 20;
/** Just above a 60 Hz vsync frame (16.7 ms) plus the odd late frame: rAF can never beat vsync. */
const FAST_MS = 18.5;
const DOWN_AFTER_MS = 2_000;
const UP_AFTER_MS = 10_000;
/** Slow for this long (not one spike) and the time counted towards a step up starts over. */
const SLOW_HOLD_MS = 250;
const MAX_UP_AFTER_MS = 160_000;
/** Smoothing of the frame time (exponential moving average weight per frame). */
const ALPHA = 0.1;
/** One frame never counts for more than this (a stall is not sustained slowness). */
const MAX_DT = 100;

export class QualityGovernor {
  #tier: Tier;
  #mode: PerfMode;
  #onTier: (t: Tier) => void;
  #avg = 1000 / 60;
  #slowFor = 0;
  #fastFor = 0;
  #upAfter = UP_AFTER_MS;
  /** Tier last reached by stepping up; stepping down out of it again means the try failed. */
  #steppedUpTo: Tier | null = null;

  constructor(onTier: (t: Tier) => void, mode: PerfMode = 'auto') {
    this.#onTier = onTier;
    this.#mode = mode;
    this.#tier = startTier(mode);
  }

  get tier(): Tier {
    return this.#tier;
  }

  get mode(): PerfMode {
    return this.#mode;
  }

  /** Switch mode: starts again from the mode's own starting tier. */
  setMode(mode: PerfMode) {
    if (mode === this.#mode) return;
    this.#mode = mode;
    this.reset();
  }

  /**
   * Start over (the wallpaper changed: the old tier measured a different load): back to the
   * mode's starting tier, smoothing and step-up backoff cleared.
   */
  reset() {
    this.#reset();
    this.#avg = 1000 / 60;
    this.#upAfter = UP_AFTER_MS;
    this.#steppedUpTo = null;
    this.#set(startTier(this.#mode));
  }

  /** One animation frame took `dtMs`. */
  frame(dtMs: number) {
    if (this.#mode === 'best' || !(dtMs > 0)) return;
    const dt = Math.min(MAX_DT, dtMs);
    this.#avg += (dt - this.#avg) * ALPHA;

    this.#slowFor = this.#avg > SLOW_MS ? this.#slowFor + dt : 0;
    // Fast time only restarts on sustained slowness: a lone long frame (a once-a-second clock
    // redraw) lifts the average for a few frames, but must not undo the 10 s already counted.
    if (this.#avg < FAST_MS) this.#fastFor += dt;
    else if (this.#slowFor >= SLOW_HOLD_MS) this.#fastFor = 0;

    if (this.#slowFor >= DOWN_AFTER_MS && this.#tier < 3) {
      if (this.#steppedUpTo === this.#tier) this.#upAfter = Math.min(MAX_UP_AFTER_MS, this.#upAfter * 2);
      this.#steppedUpTo = null;
      this.#reset();
      this.#set((this.#tier + 1) as Tier);
    } else if (this.#mode === 'auto' && this.#fastFor >= this.#upAfter && this.#tier > 1) {
      this.#reset();
      const up = (this.#tier - 1) as Tier;
      this.#steppedUpTo = up;
      this.#set(up);
    }
  }

  #reset() {
    this.#slowFor = 0;
    this.#fastFor = 0;
  }

  #set(t: Tier) {
    if (t === this.#tier) return;
    this.#tier = t;
    this.#onTier(t);
  }
}

function startTier(mode: PerfMode): Tier {
  return mode === 'smooth' ? 2 : 1;
}

// ── The Performance choice is a property of this device's screen: kept locally. ──

const PERF_KEY = 'tessel.quality';

export function loadPerfMode(): PerfMode {
  try {
    const v = localStorage.getItem(PERF_KEY);
    return v === 'best' || v === 'smooth' ? v : 'auto';
  } catch {
    return 'auto';
  }
}

export function savePerfMode(mode: PerfMode) {
  try {
    localStorage.setItem(PERF_KEY, mode);
  } catch {
    // Storage unavailable: the choice lasts this session only.
  }
}
