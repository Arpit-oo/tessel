/**
 * Structural equality for snapshot values. Every snapshot is a brand-new object tree even when
 * nothing in it changed; effects that hang off those objects (the live wallpaper's renderer,
 * picture bakes, accent sampling) must only re-run when the *value* changed.
 */

/** Deep equality for JSON-like values (plain objects, arrays, primitives). */
export function deepEqual(a: unknown, b: unknown): boolean {
  if (Object.is(a, b)) return true;
  if (typeof a !== 'object' || typeof b !== 'object' || a === null || b === null) return false;
  if (Array.isArray(a) !== Array.isArray(b)) return false;
  if (Array.isArray(a)) {
    const bb = b as unknown[];
    return a.length === bb.length && a.every((v, i) => deepEqual(v, bb[i]));
  }
  const ka = Object.keys(a);
  const kb = Object.keys(b);
  if (ka.length !== kb.length) return false;
  return ka.every((k) => Object.prototype.hasOwnProperty.call(b, k)
    && deepEqual((a as Record<string, unknown>)[k], (b as Record<string, unknown>)[k]));
}

/**
 * A memo that hands back the previous value while the next one is structurally equal, so a
 * `$derived` built on it keeps its identity (and its dependents stay quiet) across snapshots.
 */
export function keepEqual<T>(): (next: T) => T {
  let prev: { v: T } | null = null;
  return (next) => {
    if (prev && deepEqual(prev.v, next)) return prev.v;
    prev = { v: next };
    return next;
  };
}
