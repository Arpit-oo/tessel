/**
 * `use:pressable` — the deck's touch rules (fire on lift, cancel on slide-off, timed long/hold)
 * for a single control outside the tile grid.
 */
import type { Action } from 'svelte/action';
import { createPressTracker, type Has, type PressKind } from './gesture';

export interface PressableOpts {
  has: Partial<Has>;
  holdMs?: number;
  onpress: (kind: PressKind) => void;
  onactive?: (active: boolean) => void;
  disabled?: boolean;
}

const full = (h: Partial<Has>): Has => ({ tap: false, long: false, double: false, hold: false, ...h });

export const pressable: Action<HTMLElement, PressableOpts> = (el, initial) => {
  let o = initial;
  let pointer: number | null = null;
  let tracker = make();

  function make() {
    return createPressTracker({
      holdMs: o.holdMs,
      has: () => (o.disabled ? undefined : full(o.has)),
      emit: (e) => { if ('kind' in e) o.onpress(e.kind); },
      onActive: (t) => o.onactive?.(t != null),
    });
  }

  // Follow the pointer on window, not just the element: the press keeps tracking moves and the lift
  // even if the finger leaves the control or the control re-renders.
  const move = (e: PointerEvent) => { if (e.pointerId === pointer) tracker.move(e.clientX, e.clientY, e.timeStamp); };
  const up = (e: PointerEvent) => { if (e.pointerId === pointer) { release(); tracker.up(e.timeStamp); } };
  const cancel = (e: PointerEvent) => { if (e.pointerId === pointer) { release(); tracker.cancel(); } };
  function release() {
    pointer = null;
    window.removeEventListener('pointermove', move);
    window.removeEventListener('pointerup', up);
    window.removeEventListener('pointercancel', cancel);
  }
  const down = (e: PointerEvent) => {
    if (pointer != null || o.disabled || e.button !== 0) return; // primary button / touch only
    pointer = e.pointerId;
    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', up);
    window.addEventListener('pointercancel', cancel);
    tracker.down('self', e.clientX, e.clientY, e.timeStamp);
  };
  // Keyboard: Enter/Space is a tap. Hold-only controls ignore it, so a hold always means a hold.
  const key = (e: KeyboardEvent) => {
    if (o.disabled || (e.key !== 'Enter' && e.key !== ' ')) return;
    e.preventDefault();
    if (full(o.has).tap) o.onpress('tap');
  };

  el.addEventListener('pointerdown', down);
  el.addEventListener('keydown', key);
  el.addEventListener('contextmenu', prevent);

  return {
    update(next) {
      const holdChanged = next.holdMs !== o.holdMs;
      o = next;
      if (holdChanged) { tracker.cancel(); tracker = make(); }
    },
    destroy() {
      release();
      tracker.cancel();
      el.removeEventListener('pointerdown', down);
      el.removeEventListener('keydown', key);
      el.removeEventListener('contextmenu', prevent);
    },
  };
};

function prevent(e: Event) { e.preventDefault(); }
