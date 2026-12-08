import { describe, expect, it } from 'vitest';
import type { LiveLoop, LiveLoopOpts, LiveShader, Renderer } from './gl';
import { LiveWallpaper, wallpaperMotion, type LiveSpec } from './live';

const aurora: LiveShader = { scale: 0.5, maxLong: 960, frag: 'aurora' };
const orbs: LiveShader = { scale: 0.5, maxLong: 960, frag: 'orbs' };

/** Records every canvas, renderer and loop the engine makes; contexts lose like real ones. */
function harness() {
  const log: string[] = [];
  const canvases: { id: number; lost: boolean; mounted: boolean }[] = [];
  const renderers: { frag: string; destroyed: boolean; draws: number; onLost: () => void }[] = [];
  const loops: { stopped: boolean; tier: number; paused: boolean; redraws: number; opts: LiveLoopOpts }[] = [];
  const frames: number[] = [];
  let failed = false;
  const engine = new LiveWallpaper({
    makeCanvas() {
      const c = { id: canvases.length, lost: false, mounted: true };
      canvases.push(c);
      return c as unknown as HTMLCanvasElement;
    },
    dropCanvas(c) {
      (c as unknown as { mounted: boolean }).mounted = false;
    },
    createRenderer(c, frag, onLost) {
      const canvas = c as unknown as { id: number; lost: boolean };
      log.push(`compile ${frag} on canvas ${canvas.id}`);
      // A canvas whose context was lost hands back the dead context: compile fails.
      if (canvas.lost) return null;
      const r = { frag, destroyed: false, draws: 0, onLost };
      renderers.push(r);
      const renderer: Renderer = {
        resize() {},
        draw() { r.draws++; },
        destroy() {
          r.destroyed = true;
          canvas.lost = true; // WEBGL_lose_context
        },
      };
      return renderer;
    },
    createLoop(opts) {
      const l = { stopped: false, tier: opts.tier ?? 1, paused: false, redraws: 0, opts };
      loops.push(l);
      const loop: LiveLoop = {
        setTier: (t) => (l.tier = t),
        setPaused: (p) => (l.paused = p),
        redraw: () => { l.redraws++; opts.draw(0); },
        stop: () => (l.stopped = true),
      };
      return loop;
    },
    size: () => [480, 300],
    onFrame: (dt) => frames.push(dt),
    onFailed: (f) => (failed = f),
  });
  return { engine, log, canvases, renderers, loops, frames, failed: () => failed };
}

const spec = (over: Partial<LiveSpec> = {}): LiveSpec => ({
  shader: aurora,
  tier: 1,
  paused: false,
  uniforms: { colors: [[0.1, 0.1, 0.2], [0.2, 0.3, 0.5], [0.6, 0.5, 0.9], [0.5, 0.3, 1]], saturation: 1 },
  ...over,
});

describe('LiveWallpaper', () => {
  it('second_identical_snapshot_keeps_the_renderer_running', () => {
    const h = harness();
    h.engine.update(spec());
    expect(h.log).toEqual(['compile aurora on canvas 0']);
    // Navigation: the same wallpaper again, as brand-new objects all the way down.
    h.engine.update(spec());
    h.engine.update(spec());
    expect(h.log).toEqual(['compile aurora on canvas 0']); // no new renderer, no compile
    expect(h.loops).toHaveLength(1);
    expect(h.loops[0].stopped).toBe(false);
    expect(h.renderers[0].destroyed).toBe(false);
    expect(h.loops[0].redraws).toBe(0); // not even a redraw: nothing changed
    expect(h.engine.running).toBe(true);
    expect(h.failed()).toBe(false);
    // Frames keep flowing to the governor.
    h.loops[0].opts.onFrame?.(16);
    expect(h.frames).toEqual([16]);
  });

  it('changes_apply_in_place_without_recompiling', () => {
    const h = harness();
    h.engine.update(spec());
    h.engine.update(spec({ uniforms: { ...spec().uniforms, saturation: 1.3 } }));
    expect(h.loops[0].redraws).toBe(1);
    h.engine.update(spec({ uniforms: { ...spec().uniforms, saturation: 1.3 }, tier: 2 }));
    expect(h.loops[0].tier).toBe(2);
    h.engine.update(spec({ uniforms: { ...spec().uniforms, saturation: 1.3 }, tier: 2, paused: true }));
    expect(h.loops[0].paused).toBe(true);
    expect(h.log).toHaveLength(1);
  });

  it('a_new_shader_gets_a_fresh_canvas_never_a_lost_one', () => {
    const h = harness();
    h.engine.update(spec());
    h.engine.update(spec({ shader: orbs }));
    h.engine.update(spec({ shader: aurora }));
    expect(h.log).toEqual(['compile aurora on canvas 0', 'compile orbs on canvas 1', 'compile aurora on canvas 2']);
    expect(h.renderers.map((r) => r.destroyed)).toEqual([true, true, false]);
    expect(h.canvases.map((c) => c.mounted)).toEqual([false, false, true]);
    expect(h.loops.map((l) => l.stopped)).toEqual([true, true, false]);
    expect(h.failed()).toBe(false);
    // Leaving live: everything released.
    h.engine.update(spec({ shader: null }));
    expect(h.engine.running).toBe(false);
    expect(h.canvases[2].mounted).toBe(false);
  });

  it('context_loss_falls_back_then_retries_on_a_fresh_canvas', () => {
    const h = harness();
    h.engine.update(spec());
    h.renderers[0].onLost(); // GPU took the context away
    expect(h.failed()).toBe(true);
    expect(h.engine.running).toBe(false);
    expect(h.canvases[0].mounted).toBe(false);
    h.engine.update(spec()); // same wallpaper: still the fallback, no retry storm
    expect(h.log).toHaveLength(1);
    h.engine.retry(); // back in view
    expect(h.log).toEqual(['compile aurora on canvas 0', 'compile aurora on canvas 1']);
    expect(h.failed()).toBe(false);
    expect(h.engine.running).toBe(true);
  });
});

describe('wallpaperMotion', () => {
  it('every_animated_wallpaper_is_measured_or_frozen', () => {
    for (const kind of ['album_art', 'none']) {
      expect(wallpaperMotion(kind, 1, false)).toEqual({ drift: true, probe: true });
      // Tier 2: drift frozen; the probe keeps measuring so Auto can step back up.
      expect(wallpaperMotion(kind, 2, false)).toEqual({ drift: false, probe: true });
      expect(wallpaperMotion(kind, 3, false)).toEqual({ drift: false, probe: false });
      expect(wallpaperMotion(kind, 1, true)).toEqual({ drift: false, probe: false });
    }
    // The live loop reports its own frames; static kinds have nothing to measure.
    for (const kind of ['live', 'color', 'gradient', 'image'])
      expect(wallpaperMotion(kind, 1, false)).toEqual({ drift: false, probe: false });
  });
});
