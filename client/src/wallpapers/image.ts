/**
 * Picture wallpapers (an uploaded image, the current album art) are "baked" once into a bitmap
 * with their blur and saturation already applied, so the screen only ever composites a static
 * layer: no CSS filter re-run every frame under the parallax transform or behind glass tiles.
 */

/** Long side of the baked bitmap: sharp images keep detail, blurred ones need far fewer pixels. */
function bakeSize(blur: number): number {
  return blur <= 0 ? 2048 : Math.max(256, Math.round(1600 / (1 + blur / 6)));
}

async function load(src: string): Promise<HTMLImageElement> {
  const img = new Image();
  img.crossOrigin = 'anonymous';
  img.decoding = 'async';
  img.src = src;
  await img.decode();
  return img;
}

/**
 * `src` with `blur` (CSS px at screen size) and `saturation` baked in, as an object URL; `src`
 * itself when there's nothing to bake. Rejects if the image can't be loaded. Revoke blob: URLs
 * with `releaseBaked` when replaced.
 */
export async function bakeImage(src: string, blur: number, saturation: number): Promise<string> {
  if (blur <= 0 && Math.abs(saturation - 1) < 0.01) return src;
  const img = await load(src);
  const long = Math.max(img.naturalWidth, img.naturalHeight) || 1;
  const k = Math.min(1, bakeSize(blur) / long);
  const w = Math.max(1, Math.round(img.naturalWidth * k));
  const h = Math.max(1, Math.round(img.naturalHeight * k));
  const canvas = document.createElement('canvas');
  canvas.width = w;
  canvas.height = h;
  const ctx = canvas.getContext('2d');
  if (!ctx || !('filter' in ctx)) return src;
  // Blur is given at screen scale; the bitmap is smaller, so scale it down with it.
  const screenLong = Math.max(window.innerWidth, window.innerHeight) || long;
  const b = blur * (Math.max(w, h) / screenLong);
  ctx.filter = `${b > 0 ? `blur(${b.toFixed(2)}px) ` : ''}saturate(${saturation})`;
  // Overdraw the edges so the blur doesn't pull transparent black in from outside.
  const pad = Math.ceil(b * 2);
  ctx.drawImage(img, -pad, -pad, w + pad * 2, h + pad * 2);
  const blob = await new Promise<Blob | null>((r) => canvas.toBlob(r, 'image/jpeg', 0.9));
  return blob ? URL.createObjectURL(blob) : src;
}

export function releaseBaked(url: string | null | undefined) {
  if (url?.startsWith('blob:')) URL.revokeObjectURL(url);
}
