/**
 * Which clock cards show their timer face instead of the time (the small switch on the card).
 * A property of this screen, not the config: kept in localStorage, by tile id. A tile id is the
 * card's TOML `id` (`"home/clock"`) whenever it has one, which every card the editor adds or moves
 * does and the shipped clock does; so moving a card keeps its face. Only a hand-written card with
 * no `id` is known by its position, and the host forgets that face's timer once it moves.
 */
import { SvelteSet } from 'svelte/reactivity';

const KEY = 'tessel.clockFaces';

function load(): string[] {
  try {
    const v: unknown = JSON.parse(localStorage.getItem(KEY) ?? '[]');
    return Array.isArray(v) ? v.filter((x): x is string => typeof x === 'string') : [];
  } catch {
    return [];
  }
}

class ClockFaces {
  /** Clock tiles turned to their timer face. */
  readonly timer = new SvelteSet<string>(load());

  toggle(tile: string): void {
    if (!this.timer.delete(tile)) this.timer.add(tile);
    try {
      localStorage.setItem(KEY, JSON.stringify([...this.timer]));
    } catch {
      // Storage full or off: the switch still works for this session.
    }
  }
}

export const clockFaces = new ClockFaces();
