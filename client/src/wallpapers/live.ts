/**
 * Lifecycle of the live (WebGL) wallpaper, kept out of the component so it can be tested.
 *
 * Rules that keep it alive for days:
 * - It is driven by *values*: `update()` with a spec equal to the current one does nothing — no
 *   new renderer, no shader compile, no loop restart. (Snapshots arrive as new objects on every
 *   navigation; identity churn must not reach the GPU.)
 * - Every renderer gets a canvas of its own. A renderer's teardown loses its context
 *   (`WEBGL_lose_context`) to hand the GPU memory back at once, and a lost context is never
 *   reused: `getContext` on that canvas would return the dead context, shaders would fail to
 *   compile and the wallpaper would fall back to the gradient for good.
 * - A real context loss (backgrounding, GPU pressure) falls back to the static paint and tries
 *   again, on a fresh canvas, at the next `retry()` (the deck coming back into view) or shader change.
 */
import type { Tier } from '../lib/quality';
import { deepEqual } from '../lib/stable';
import type { LiveLoop, LiveLoopOpts, LiveShader, LiveUniforms, Renderer } from './gl';

export interface LiveSpec {
  /** Shader to run, or null when the wallpaper isn't live. */
  shader: LiveShader | null;
  tier: Tier;
  paused: boolean;
  uniforms: Omit<LiveUniforms, 'seed'>;
}

export interface LiveDeps {
  /** A new canvas, mounted where the wallpaper shows. */
  makeCanvas(): HTMLCanvasElement;
  /** Unmount a canvas made by `makeCanvas` (it is never used again). */
  dropCanvas(c: HTMLCanvasElement): void;
  createRenderer(c: HTMLCanvasElement, frag: string, onLost: () => void): Renderer | null;
  createLoop(o: LiveLoopOpts): LiveLoop;
  /** Canvas pixel size for a shader at a tier (follows the box). */
  size(shader: LiveShader, tier: Tier): [number, number];
  /** Frame times, for the quality governor. */
  onFrame?(dtMs: number): void;
  /** WebGL failed (true: show the static paint) or is running again (false). */
  onFailed?(failed: boolean): void;
}

export class LiveWallpaper {
  #d: LiveDeps;
  #spec: LiveSpec | null = null;
  #run: { shader: LiveShader; canvas: HTMLCanvasElement; renderer: Renderer; loop: LiveLoop } | null = null;
  /** The shader that failed: not retried until it changes or `retry()`. */
  #failed: LiveShader | null = null;

  constructor(deps: LiveDeps) {
    this.#d = deps;
  }

  get running(): boolean {
    return this.#run !== null;
  }

  update(next: LiveSpec) {
    const prev = this.#spec;
    if (prev && deepEqual(prev, next)) return;
    this.#spec = { ...next, uniforms: { ...next.uniforms, colors: next.uniforms.colors.map((c) => [...c] as [number, number, number]) } };

    if (next.shader !== (this.#run?.shader ?? null)) {
      if (next.shader !== this.#failed) this.#failed = null;
      this.#start();
      return;
    }
    const run = this.#run;
    if (!run) return;
    if (!prev || prev.tier !== next.tier) {
      this.resize();
      run.loop.setTier(next.tier);
    }
    run.loop.setPaused(next.paused);
    if (!prev || !deepEqual(prev.uniforms, next.uniforms)) run.loop.redraw();
  }

  /** The box changed size. */
  resize() {
    const run = this.#run;
    const spec = this.#spec;
    if (!run || !spec) return;
    run.renderer.resize(...this.#d.size(run.shader, spec.tier));
    run.loop.redraw();
  }

  /** After a context loss: try again on a fresh canvas. */
  retry() {
    if (this.#run || !this.#failed) return;
    this.#failed = null;
    this.#start();
  }

  destroy() {
    this.#stop();
    this.#spec = null;
  }

  #start() {
    this.#stop();
    const spec = this.#spec;
    const shader = spec?.shader;
    if (!spec || !shader) {
      this.#d.onFailed?.(false);
      return;
    }
    if (this.#failed === shader) return;
    const canvas = this.#d.makeCanvas();
    let lost = false;
    const renderer = this.#d.createRenderer(canvas, shader.frag, () => {
      lost = true;
      this.#fail(shader);
    });
    if (!renderer || lost) {
      renderer?.destroy();
      this.#d.dropCanvas(canvas);
      this.#fail(shader);
      return;
    }
    renderer.resize(...this.#d.size(shader, spec.tier));
    const loop = this.#d.createLoop({
      tier: spec.tier,
      draw: (t) => {
        const u = this.#spec?.uniforms;
        if (u) renderer.draw(t, { ...u, seed: Math.random() });
      },
      onFrame: (dt) => this.#d.onFrame?.(dt),
    });
    loop.setPaused(spec.paused);
    this.#run = { shader, canvas, renderer, loop };
    this.#d.onFailed?.(false);
  }

  #fail(shader: LiveShader) {
    this.#failed = shader;
    this.#stop();
    this.#d.onFailed?.(true);
  }

  #stop() {
    const run = this.#run;
    if (!run) return;
    this.#run = null;
    run.loop.stop();
    run.renderer.destroy();
    this.#d.dropCanvas(run.canvas);
  }
}

/**
 * What moves on screen for a wallpaper kind at a tier, and who measures it (spec §8: the client
 * measures frame time while anything animates).
 * - `live`: the shader loop paces itself and reports every frame.
 * - `album_art` and `none` drift by CSS animation under the glass; a frame probe (an empty live
 *   loop) reports frame times for them. The drift runs at tier 1 only: from tier 2 it is frozen
 *   (the glass then re-blurs a still layer). The probe keeps measuring at tier 2 so Auto can step
 *   back up; at tier 3 nothing runs.
 * - `color`, `gradient`, `image`: static (tilt parallax only eases briefly after a tilt).
 */
export function wallpaperMotion(kind: string, tier: Tier, paused: boolean): { drift: boolean; probe: boolean } {
  const drifts = kind === 'album_art' || kind === 'none';
  return {
    drift: drifts && tier === 1 && !paused,
    probe: drifts && tier < 3 && !paused,
  };
}
