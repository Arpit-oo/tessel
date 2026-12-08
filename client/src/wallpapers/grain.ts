/**
 * Grain: a slowly turning two-tone gradient with two wandering glows, under animated film grain
 * (a new grain pattern every frame, luma-only, stronger in the shadows). Grain needs pixels, so
 * this one renders at a higher fraction of the screen; the maths is a single hash per pixel.
 */
import type { LiveShader } from './gl';

export const grain: LiveShader = {
  scale: 0.6,
  maxLong: 1024,
  frag: /* glsl */ `
void main() {
  vec2 uv = gl_FragCoord.xy / u_res;
  float asp = u_res.x / u_res.y;
  float a = 0.9 + 0.4 * sin(u_ph.x);
  vec2 dir = vec2(cos(a), sin(a));
  float g = clamp(dot(uv - 0.5, dir) * 1.15 + 0.5, 0.0, 1.0);
  vec3 col = mix(u_c0, u_c1, smoothstep(0.0, 1.0, g));

  vec2 p = vec2(uv.x * asp, uv.y);
  vec2 g1 = vec2((0.25 + 0.16 * sin(u_ph.y)) * asp, 0.78 + 0.12 * cos(u_ph.z));
  vec2 g2 = vec2((0.78 + 0.14 * cos(u_ph.y * 1.3)) * asp, 0.22 + 0.12 * sin(u_ph.w * 1.7));
  vec2 d1 = p - g1;
  vec2 d2 = p - g2;
  col += u_c2 * exp(-dot(d1, d1) * 3.0) * 0.5;
  col += u_c3 * exp(-dot(d2, d2) * 3.6) * 0.45;

  float n = hash(floor(gl_FragCoord.xy) + fract(u_seed) * 731.0) - 0.5;
  float l = dot(col, vec3(0.2126, 0.7152, 0.0722));
  col += n * (0.11 * (1.0 - l) + 0.025);

  vec2 v = (uv - 0.5) * vec2(1.0, 1.1);
  col *= 1.0 - 0.5 * dot(v, v);
  gl_FragColor = vec4(finish(col), 1.0);
}
`,
};
