/**
 * Aurora: three accent-tinted curtains of light over a night gradient. Each curtain has a sharp
 * lower hem and a long glow fading upward, streaked with slow vertical rays (one noise lookup per
 * curtain). Soft everywhere, so it renders at a low resolution and is upscaled for free.
 */
import type { LiveShader } from './gl';

export const aurora: LiveShader = {
  scale: 0.4,
  maxLong: 640,
  frag: /* glsl */ `
void main() {
  vec2 uv = gl_FragCoord.xy / u_res;
  float asp = u_res.x / u_res.y;
  vec2 p = vec2((uv.x - 0.5) * asp, uv.y - 0.5);

  vec3 col = mix(u_c0, u_c1 * 0.6, smoothstep(-0.2, 1.15, uv.y));
  vec3 acc = vec3(0.0);
  for (int i = 0; i < 3; i++) {
    float fi = float(i);
    float x = p.x * (0.85 + fi * 0.3);
    float y0 = 0.64 - fi * 0.15
      + 0.085 * sin(x * 1.7 + u_ph.x + fi * 2.1)
      + 0.045 * sin(x * 3.9 - u_ph.y * 1.6 + fi * 0.7)
      + 0.05 * sin(u_ph.z + fi * 1.3);
    float d = uv.y - y0;
    float shape = d < 0.0 ? exp(-d * d * 150.0) : exp(-d * 5.5) * exp(-d * d * 5.0);
    float rays = 0.3 + 0.7 * noise(vec2(x * 10.0 + sin(u_ph.w + fi) * 1.6 + fi * 7.0, fi * 3.0 + uv.y * 0.5));
    // Each curtain shifts hue along its height: accent at the hem, highlight in the glow.
    vec3 tint = mix(i == 1 ? u_c2 : u_c3, i == 1 ? u_c3 : u_c2, clamp(d * 3.0 + 0.3, 0.0, 1.0));
    acc += tint * shape * rays * (0.95 - fi * 0.2);
  }
  col += acc * 1.05;

  vec2 v = p * vec2(0.75 / asp, 1.05);
  col *= 1.0 - 0.55 * dot(v, v);
  gl_FragColor = vec4(finish(col), 1.0);
}
`,
};
