/**
 * Touch gesture recognition for deck tiles. Pure logic: callers feed pointer samples, the tracker
 * emits presses and swipes. Rules (spec §10): highlight on touch-down, fire on lift, cancel on
 * slide-off, a swipe never presses, hold-to-confirm fires only after the full hold time.
 */
export type PressKind = 'tap' | 'long' | 'double' | 'hold';
export interface Has { tap: boolean; long: boolean; double: boolean; hold: boolean }
export type GestureEvent = { tile: string; kind: PressKind } | { swipe: 'left' | 'right' };

export interface PressOpts {
  longMs?: number;
  doubleMs?: number;
  holdMs?: number;
  /** Movement (px) beyond which the press is cancelled. */
  slop?: number;
  /** Horizontal travel (px) that makes a gesture a swipe. */
  swipePx?: number;
  /** Which triggers a tile has; `undefined` for a non-tile (background) touch. */
  has: (tile: string) => Has | undefined;
  emit: (e: GestureEvent) => void;
  /** Tile currently highlighted (pressed), or null. */
  onActive?: (tile: string | null) => void;
  /**
   * "Hold to explain": called when a card is held. On a card with no long/hold action the hold
   * replaces the press (the lift then does nothing); on one with a hold action it shows while the
   * ring fills; on one with a long action it shows when the long press fires.
   */
  onHint?: (tile: string) => void;
  /** Which tiles explain themselves when held. Default: none. */
  hintable?: (tile: string) => boolean;
  /** How long a hold takes to explain a card with no long/hold action (ms). */
  hintMs?: number;
}

export interface PressTracker {
  down(tile: string | null, x: number, y: number, t: number): void;
  move(x: number, y: number, t: number): void;
  up(t: number): void;
  cancel(): void;
}

interface Touch {
  tile: string | null;
  has: Has | undefined;
  x0: number;
  y0: number;
  dx: number;
  dy: number;
  /** Press cancelled by movement (may still become a swipe). */
  slid: boolean;
  /** A long/hold already fired; the lift does nothing. */
  fired: boolean;
  /** `long` timer elapsed while `hold` is still pending: lift fires `long`. */
  longReady: boolean;
}

export function createPressTracker(opts: PressOpts): PressTracker {
  const longMs = opts.longMs ?? 500;
  const doubleMs = opts.doubleMs ?? 250;
  const holdMs = opts.holdMs ?? 800;
  const slop = opts.slop ?? 12;
  const swipePx = opts.swipePx ?? 40;
  const hintMs = opts.hintMs ?? 450;
  /** Shown during a hold-to-confirm, before it fires. */
  const holdHintMs = Math.min(250, holdMs / 2);

  let cur: Touch | null = null;
  let timers: ReturnType<typeof setTimeout>[] = [];
  /** First tap of a possible double tap, waiting for the second. */
  let pendingTap: { tile: string; timer: ReturnType<typeof setTimeout> } | null = null;

  const active = (tile: string | null) => opts.onActive?.(tile);
  const clearTimers = () => { timers.forEach(clearTimeout); timers = []; };

  function flushPendingTap() {
    if (!pendingTap) return;
    clearTimeout(pendingTap.timer);
    const tile = pendingTap.tile;
    pendingTap = null;
    opts.emit({ tile, kind: 'tap' });
  }

  function down(tile: string | null, x: number, y: number, _t: number) {
    clearTimers();
    const has = tile != null ? opts.has(tile) : undefined;
    // A second touch on another tile resolves the first as a plain tap.
    if (pendingTap && pendingTap.tile !== tile) flushPendingTap();
    cur = { tile, has, x0: x, y0: y, dx: 0, dy: 0, slid: false, fired: false, longReady: false };
    if (tile == null || !has) return;
    active(tile);
    const c = cur;
    const hint = opts.onHint && opts.hintable?.(tile) ? opts.onHint : null;
    if (hint) {
      if (has.hold) {
        timers.push(setTimeout(() => hint(tile), holdHintMs));
      } else if (!has.long) {
        timers.push(setTimeout(() => {
          c.fired = true; // the hold explained the card instead of pressing it
          active(null);
          hint(tile);
        }, hintMs));
      }
    }
    if (has.hold) {
      timers.push(setTimeout(() => {
        c.fired = true;
        active(null);
        opts.emit({ tile, kind: 'hold' });
      }, holdMs));
    }
    if (has.long) {
      timers.push(setTimeout(() => {
        if (has.hold) { c.longReady = true; return; } // long + hold: lift before hold = long
        c.fired = true;
        active(null);
        opts.emit({ tile, kind: 'long' });
        if (hint) hint(tile);
      }, longMs));
    }
  }

  function move(x: number, y: number, _t: number) {
    const c = cur;
    if (!c) return;
    c.dx = x - c.x0;
    c.dy = y - c.y0;
    if (!c.slid && !c.fired && Math.hypot(c.dx, c.dy) > slop) {
      c.slid = true;
      clearTimers();
      active(null);
    }
  }

  function up(_t: number) {
    const c = cur;
    cur = null;
    clearTimers();
    if (!c) return;
    active(null);
    if (c.slid || c.fired) {
      // Swipe (only if no long/hold already fired): mostly-horizontal travel past the threshold.
      if (!c.fired && Math.abs(c.dx) > swipePx && Math.abs(c.dx) > Math.abs(c.dy)) {
        if (pendingTap) flushPendingTap();
        opts.emit({ swipe: c.dx > 0 ? 'right' : 'left' });
      }
      return;
    }
    const { tile, has } = c;
    if (tile == null || !has) return;
    if (c.longReady && has.long) { opts.emit({ tile, kind: 'long' }); return; }
    if (has.double) {
      if (pendingTap && pendingTap.tile === tile) {
        clearTimeout(pendingTap.timer);
        pendingTap = null;
        opts.emit({ tile, kind: 'double' });
        return;
      }
      pendingTap = { tile, timer: setTimeout(() => { pendingTap = null; if (has.tap) opts.emit({ tile, kind: 'tap' }); }, doubleMs) };
      return;
    }
    if (has.tap) opts.emit({ tile, kind: 'tap' });
  }

  /** Drop everything, including a tap still waiting for a possible second tap. */
  function cancel() {
    clearTimers();
    if (pendingTap) { clearTimeout(pendingTap.timer); pendingTap = null; }
    cur = null;
    active(null);
  }

  return { down, move, up, cancel };
}
