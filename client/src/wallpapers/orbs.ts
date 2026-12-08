/**
 * Orbs: five large, soft colour blobs on slow Lissajous paths, painted over each other like
 * out-of-focus lights. Pure arithmetic (no noise): the cheapest of the three.
 */
import type { LiveShader } from './gl';

export const orbs: LiveShader = {
  scale: 0.3,
  maxLong: 480,
  frag: /* glsl */ `
void main() {
  vec2 uv = gl_FragCoord.xy / u_res;
  float asp = u_res.x / u_res.y;
  vec2 p = vec2(uv.x * asp, uv.y);

  vec3 col = mix(u_c0, u_c1 * 0.7, uv.y * 0.7);
  for (int i = 0; i < 5; i++) {
    float fi = float(i);
    vec2 c = vec2(
      (0.5 + 0.4 * sin(u_ph.x * (1.0 + fi * 0.27) + fi * 2.4)) * asp,
      0.5 + 0.38 * cos(u_ph.y * (1.0 + fi * 0.19) + fi * 1.7));
    float r = 0.32 + 0.09 * sin(u_ph.z * (1.0 + fi * 0.3) + fi * 1.9);
    vec2 d = p - c;
    float w = exp(-dot(d, d) / (r * r) * 1.7);
    vec3 tint = i == 0 ? u_c3
      : i == 1 ? u_c2
      : i == 2 ? mix(u_c1, u_c2, 0.6)
      : i == 3 ? mix(u_c2, u_c3, 0.5)
      : mix(u_c3, u_c1, 0.45);
    col = mix(col, tint, w * 0.72);
  }

  vec2 v = (uv - 0.5) * vec2(1.0, 1.1);
  col *= 1.0 - 0.6 * dot(v, v);
  gl_FragColor = vec4(finish(col), 1.0);
}
`,
};
