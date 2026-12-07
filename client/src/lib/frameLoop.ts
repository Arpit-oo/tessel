/**
 * requestAnimationFrame scheduler for streamed animations (the visualizer). It runs only while data
 * frames keep arriving, or `step` reports values still easing toward their target; then it stops
 * until the next `frame()`. Nothing runs while the stream is silent, hidden or stopped.
 */
export interface FrameLoopOpts {
  /** Advance and draw one frame; return true while anything is still moving. */
  step: (dt: number) => boolean;
  /** Keep running this long after the last data frame. */
  idleMs?: number;
  now?: () => number;
  raf?: (cb: (t: number) => void) => number;
  caf?: (id: number) => void;
}

export interface FrameLoop {
  /** A data frame arrived: run (and keep running for `idleMs`). */
  frame(): void;
  /** Draw at least once more (resize, colour change); doesn't extend the frame window. */
  kick(): void;
  stop(): void;
}

export function createFrameLoop(o: FrameLoopOpts): FrameLoop {
  const idleMs = o.idleMs ?? 250;
  const now = o.now ?? (() => performance.now());
  const raf = o.raf ?? ((cb) => requestAnimationFrame(cb));
  const caf = o.caf ?? ((id) => cancelAnimationFrame(id));

  let id = 0;
  let lastT = 0;
  let lastFrameAt = -Infinity;

  function tick(t: number) {
    id = 0;
    const dt = lastT ? Math.min(100, t - lastT) : 16;
    lastT = t;
    const moving = o.step(dt);
    if (moving || now() - lastFrameAt < idleMs) id = raf(tick);
  }
  function kick() {
    if (!id) {
      lastT = 0;
      id = raf(tick);
    }
  }
  return {
    frame() {
      lastFrameAt = now();
      kick();
    },
    kick,
    stop() {
      if (id) caf(id);
      id = 0;
    },
  };
}
