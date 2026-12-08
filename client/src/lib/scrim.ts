/**
 * When a tap on a sheet's scrim should close the sheet: only when the press also started on the
 * scrim. A card editor opens on the pointerup of a tap, and the click of that same tap then lands
 * on the freshly mounted scrim (a ghost click on touch screens); it must not close the sheet again.
 * Same for a drag that starts inside the sheet and is released outside it.
 */
type Ev = { target: unknown; currentTarget: unknown };

export function scrimGuard() {
  let pressed = false;
  return {
    down(e: Ev) {
      pressed = e.target === e.currentTarget;
    },
    /** True when this click should close the sheet. */
    click(e: Ev): boolean {
      const ok = pressed && e.target === e.currentTarget;
      pressed = false;
      return ok;
    },
  };
}
