/**
 * Idle detection for the screensaver: `onIdle` fires once after `minutes` without `touch()`.
 * `minutes <= 0` disables it; `setPaused(true)` holds it off (e.g. while a permission card waits).
 */
export interface IdleTimer {
  /** Activity: restart the countdown. */
  touch(): void;
  setMinutes(m: number): void;
  setPaused(p: boolean): void;
  stop(): void;
}

export function createIdleTimer(o: { minutes: number; onIdle: () => void }): IdleTimer {
  let minutes = o.minutes;
  let paused = false;
  let timer: ReturnType<typeof setTimeout> | undefined;

  function arm() {
    clearTimeout(timer);
    timer = undefined;
    if (paused || !(minutes > 0)) return;
    timer = setTimeout(() => {
      timer = undefined;
      o.onIdle();
    }, minutes * 60_000);
  }
  arm();

  return {
    touch: arm,
    setMinutes(m) {
      if (m === minutes) return;
      minutes = m;
      arm();
    },
    setPaused(p) {
      if (p === paused) return;
      paused = p;
      arm();
    },
    stop() {
      clearTimeout(timer);
      timer = undefined;
      paused = true;
    },
  };
}
