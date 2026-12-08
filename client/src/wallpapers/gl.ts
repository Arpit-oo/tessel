/**
 * Tiny WebGL runner for the live wallpapers, and the loop that paces it.
 *
 * Shaders are written for a modest mobile GPU (Mali-G52): one full-screen triangle, mediump
 * colour maths (highp only for hashing coordinates), a handful of noise lookups, no loops over
 * textures. The canvas is drawn at a fraction of the CSS size and upscaled by the compositor.
 * All motion is driven by bounded phases computed on the CPU (`u_ph`), so time never loses
 * precision in the shader however long the deck runs.
 */
import { createFrameLoop } from '../lib/frameLoop';
import type { Tier } from '../lib/quality';

// ── Loop ─────────────────────────────────────────────────────────────────────

interface VisibilitySource {
  readonly hidden: boolean;
  addEventListener(type: 'visibilitychange', l: () => void): void;
  removeEventListener(type: 'visibilitychange', l: () => void): void;
}

export interface LiveLoopOpts {
  /** Draw one frame at animation time `tSec` (advances only while the loop runs). */
  draw: (tSec: number) => void;
  /** Every animation frame's duration (ms), for the quality governor. Not called at tier 3. */
  onFrame?: (dtMs: number) => void;
  tier?: Tier;
  doc?: VisibilitySource;
  now?: () => number;
  raf?: (cb: (t: number) => void) => number;
  caf?: (id: number) => void;
}

export interface LiveLoop {
  setTier(t: Tier): void;
  /** Paused (screensaver over it): no frames at all. */
  setPaused(p: boolean): void;
  /** Draw again now with the current time (resize, colour change) without advancing it. */
  redraw(): void;
  stop(): void;
}

/** Frame interval per tier: 30 fps, 15 fps, one still frame. */
const INTERVAL: Record<Tier, number> = { 1: 1000 / 30, 2: 1000 / 15, 3: Infinity };
/** rAF jitter allowance, so a 60 Hz display really gets every second frame at 30 fps. */
const SLACK_MS = 4;

export function createLiveLoop(o: LiveLoopOpts): LiveLoop {
  const doc = o.doc ?? document;
  let tier: Tier = o.tier ?? 1;
  let paused = false;
  let stopped = false;
  let t = 0;
  let due = 0;
  let stillDrawn = false;

  const loop = createFrameLoop({
    idleMs: 0,
    now: o.now,
    raf: o.raf,
    caf: o.caf,
    step(dt) {
      if (tier === 3) {
        if (!stillDrawn) o.draw(t / 1000);
        stillDrawn = true;
        return false;
      }
      o.onFrame?.(dt);
      t += dt;
      due += dt;
      if (due >= INTERVAL[tier] - SLACK_MS) {
        due = Math.min(due - INTERVAL[tier], INTERVAL[tier]);
        o.draw(t / 1000);
      }
      return true;
    },
  });

  const canRun = () => !stopped && !paused && !doc.hidden;
  function start() {
    if (!canRun()) return;
    due = INTERVAL[tier]; // draw on the first frame
    loop.kick();
  }
  const onVisibility = () => (doc.hidden ? loop.stop() : start());
  doc.addEventListener('visibilitychange', onVisibility);
  start();

  return {
    setTier(next) {
      if (next === tier) return;
      tier = next;
      stillDrawn = false;
      loop.stop();
      start();
    },
    setPaused(p) {
      if (p === paused) return;
      paused = p;
      if (p) loop.stop();
      else start();
    },
    redraw() {
      if (!stopped) o.draw(t / 1000);
    },
    stop() {
      stopped = true;
      loop.stop();
      doc.removeEventListener('visibilitychange', onVisibility);
    },
  };
}

// ── Renderer ─────────────────────────────────────────────────────────────────

/** One live wallpaper: a fragment shader body (after PRELUDE) and how finely to render it. */
export interface LiveShader {
  /** Canvas pixels per CSS pixel at tier 1 (tier 2 halves it). */
  scale: number;
  /** Cap on the canvas's long side at tier 1, in pixels. */
  maxLong: number;
  frag: string;
}

/** Canvas size for a CSS box: `scale` per CSS px, long side capped, halved again at tier 2. */
export function canvasSize(cssW: number, cssH: number, s: LiveShader, tier: Tier): [number, number] {
  let k = s.scale;
  const long = Math.max(cssW, cssH) * k;
  if (long > s.maxLong) k *= s.maxLong / long;
  if (tier === 2) k /= 2;
  return [Math.max(1, Math.round(cssW * k)), Math.max(1, Math.round(cssH * k))];
}

/** Shared GLSL: precision, uniforms, hash/noise, and the finishing pass (saturation, dither). */
export const PRELUDE = /* glsl */ `
precision mediump float;
#ifdef GL_FRAGMENT_PRECISION_HIGH
#define HP highp
#else
#define HP mediump
#endif
uniform vec2 u_res;
uniform vec4 u_ph;
uniform float u_seed;
uniform float u_sat;
uniform vec3 u_c0;
uniform vec3 u_c1;
uniform vec3 u_c2;
uniform vec3 u_c3;

float hash(HP vec2 p) {
  HP vec3 p3 = fract(vec3(p.xyx) * 0.1031);
  p3 += dot(p3, p3.yzx + 33.33);
  return fract((p3.x + p3.y) * p3.z);
}
float noise(HP vec2 p) {
  HP vec2 i = floor(p);
  vec2 f = fract(p);
  vec2 u = f * f * (3.0 - 2.0 * f);
  return mix(mix(hash(i), hash(i + vec2(1.0, 0.0)), u.x),
             mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), u.x), u.y);
}
vec3 finish(vec3 c) {
  float l = dot(c, vec3(0.2126, 0.7152, 0.0722));
  c = mix(vec3(l), c, u_sat);
  // Dither: kills banding when the low-res canvas is stretched over the screen.
  c += (hash(gl_FragCoord.xy + u_seed * 61.0) - 0.5) * (2.0 / 255.0);
  return clamp(c, 0.0, 1.0);
}
`;

const VERT = `
attribute vec2 a;
void main() { gl_Position = vec4(a, 0.0, 1.0); }
`;

/** Base angular speeds (rad/s) of the four motion phases. Slow: a wallpaper should drift. */
const SPEEDS = [0.11, 0.073, 0.047, 0.029];
const TAU = Math.PI * 2;

export interface LiveUniforms {
  /** Four colours, 0..1 RGB: deep base, mid, highlight, accent. */
  colors: [number, number, number][];
  saturation: number;
  /** Changes per frame where a shader animates grain. */
  seed: number;
}

export interface Renderer {
  resize(w: number, h: number): void;
  draw(tSec: number, u: LiveUniforms): void;
  destroy(): void;
}

/** A renderer for one fragment shader body, or `null` when WebGL is unavailable or fails. */
export function createRenderer(canvas: HTMLCanvasElement, frag: string, onLost: () => void): Renderer | null {
  const gl = canvas.getContext('webgl', {
    alpha: false,
    antialias: false,
    depth: false,
    stencil: false,
    premultipliedAlpha: false,
    preserveDrawingBuffer: false,
    powerPreference: 'low-power',
  });
  if (!gl) return null;
  // A context lost earlier on this canvas comes back dead: never build on it.
  if (gl.isContextLost()) return null;
  const release = (prog: WebGLProgram | null, ...shaders: (WebGLShader | null)[]) => {
    if (prog) gl.deleteProgram(prog);
    for (const s of shaders) if (s) gl.deleteShader(s);
    gl.getExtension('WEBGL_lose_context')?.loseContext();
    return null;
  };

  const compile = (type: number, src: string) => {
    const s = gl.createShader(type)!;
    gl.shaderSource(s, src);
    gl.compileShader(s);
    if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) {
      console.warn('wallpaper shader:', gl.getShaderInfoLog(s));
      gl.deleteShader(s);
      return null;
    }
    return s;
  };
  const vs = compile(gl.VERTEX_SHADER, VERT);
  const fs = compile(gl.FRAGMENT_SHADER, PRELUDE + frag);
  if (!vs || !fs) return release(null, vs, fs);
  const prog = gl.createProgram()!;
  gl.attachShader(prog, vs);
  gl.attachShader(prog, fs);
  gl.bindAttribLocation(prog, 0, 'a');
  gl.linkProgram(prog);
  if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) return release(prog, vs, fs);
  gl.useProgram(prog);

  const buf = gl.createBuffer();
  gl.bindBuffer(gl.ARRAY_BUFFER, buf);
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
  gl.enableVertexAttribArray(0);
  gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);

  const loc = (n: string) => gl.getUniformLocation(prog, n);
  const uRes = loc('u_res');
  const uPh = loc('u_ph');
  const uSeed = loc('u_seed');
  const uSat = loc('u_sat');
  const uC = [loc('u_c0'), loc('u_c1'), loc('u_c2'), loc('u_c3')];

  let lost = false;
  const onContextLost = (e: Event) => {
    e.preventDefault();
    lost = true;
    onLost();
  };
  canvas.addEventListener('webglcontextlost', onContextLost);

  return {
    resize(w, h) {
      if (canvas.width !== w || canvas.height !== h) {
        canvas.width = w;
        canvas.height = h;
      }
      gl.viewport(0, 0, w, h);
    },
    draw(tSec, u) {
      if (lost) return;
      gl.uniform2f(uRes, canvas.width, canvas.height);
      // Phases wrap at 2π on the CPU (double precision): no drift or jumps after hours.
      gl.uniform4f(uPh, ...(SPEEDS.map((s) => (tSec * s) % TAU) as [number, number, number, number]));
      gl.uniform1f(uSeed, u.seed);
      gl.uniform1f(uSat, u.saturation);
      u.colors.forEach((c, i) => gl.uniform3f(uC[i], c[0], c[1], c[2]));
      gl.drawArrays(gl.TRIANGLES, 0, 3);
    },
    /** Frees the GPU objects and loses the context: the canvas must not be used again. */
    destroy() {
      canvas.removeEventListener('webglcontextlost', onContextLost);
      gl.deleteBuffer(buf);
      gl.deleteProgram(prog);
      gl.deleteShader(vs);
      gl.deleteShader(fs);
      gl.getExtension('WEBGL_lose_context')?.loseContext();
    },
  };
}
