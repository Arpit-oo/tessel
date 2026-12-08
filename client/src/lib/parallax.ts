/**
 * Tilt parallax for the wallpaper: device orientation (no permission needed in the Android
 * WebView) moves the layer a few pixels against the tilt, so the tiles seem to float above it.
 * The rest position follows how the tablet is held (slowly), readings are eased toward on rAF,
 * and the rAF stops once the layer has settled. Desktop browsers never fire the event: no-op.
 */

export interface Tilt { beta: number; gamma: number }

/** Degrees of tilt (from the rest position) that reach the full offset. */
const FULL_TILT_DEG = 18;
/** How fast the rest position follows the current hold (per reading). */
const REST_FOLLOW = 0.015;
/** Easing per frame toward the target offset. */
const EASE = 0.1;

const clamp1 = (v: number) => Math.max(-1, Math.min(1, v));

/**
 * Offset (px) for a tilt relative to `rest`, in screen axes. `angle` is the screen orientation
 * (0, 90, 180, 270): device axes rotate with it. The layer moves against the tilt.
 */
export function tiltOffset(t: Tilt, rest: Tilt, angle: number, maxPx: number): { x: number; y: number } {
  const dx = clamp1((t.gamma - rest.gamma) / FULL_TILT_DEG);
  const dy = clamp1((t.beta - rest.beta) / FULL_TILT_DEG);
  let x: number, y: number;
  switch (((angle % 360) + 360) % 360) {
    case 90: [x, y] = [dy, -dx]; break;
    case 180: [x, y] = [-dx, -dy]; break;
    case 270: [x, y] = [-dy, dx]; break;
    default: [x, y] = [dx, dy];
  }
  return { x: -x * maxPx, y: -y * maxPx };
}

/** Drive `el`'s transform from device tilt. Returns the stop function. */
export function startParallax(el: HTMLElement, maxPx = 12): () => void {
  let rest: Tilt | null = null;
  let target = { x: 0, y: 0 };
  const cur = { x: 0, y: 0 };
  let raf = 0;

  const paint = () => {
    raf = 0;
    cur.x += (target.x - cur.x) * EASE;
    cur.y += (target.y - cur.y) * EASE;
    el.style.transform = `translate3d(${cur.x.toFixed(2)}px, ${cur.y.toFixed(2)}px, 0)`;
    if (Math.abs(target.x - cur.x) > 0.05 || Math.abs(target.y - cur.y) > 0.05) raf = requestAnimationFrame(paint);
  };

  const onTilt = (e: DeviceOrientationEvent) => {
    if (e.beta == null || e.gamma == null) return;
    const t = { beta: e.beta, gamma: e.gamma };
    if (!rest) rest = { ...t };
    rest.beta += (t.beta - rest.beta) * REST_FOLLOW;
    rest.gamma += (t.gamma - rest.gamma) * REST_FOLLOW;
    const angle = screen.orientation?.angle ?? 0;
    target = tiltOffset(t, rest, angle, maxPx);
    if (!raf) raf = requestAnimationFrame(paint);
  };

  window.addEventListener('deviceorientation', onTilt);
  return () => {
    window.removeEventListener('deviceorientation', onTilt);
    if (raf) cancelAnimationFrame(raf);
    raf = 0;
    el.style.transform = '';
  };
}
