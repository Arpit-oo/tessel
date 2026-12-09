/**
 * Glue between Tessel and Bountiful Lyrics' Stage (vendor/bountiful-lyrics/packages/core, used
 * unchanged): its CSS and fonts, a device's lyrics look as Bountiful settings, the album-art URL
 * and the album palette.
 */
import { paletteFromPixels, type Palette } from '@bountiful/core/color';
import { FONT_LABELS } from '@bountiful/core/fonts';
import { DEFAULT_SETTINGS, sanitizeSettings, type Settings } from '@bountiful/core/settings';
import { apiUrl, isPcEditor } from './host';
import type { AlbumLook, LyricBackground, LyricFont, LyricGlow, LyricsLook, LyricStyle } from './protocol';
import { TOKEN_KEY } from './ws';

/** The Stage and its stylesheet: a chunk of its own, loaded the first time a stage mounts. */
export type BountifulCore = typeof import('@bountiful/core');
let core: Promise<BountifulCore> | null = null;
export function loadBountiful(): Promise<BountifulCore> {
  core ??= import('@bountiful/core').then((m) => {
    const style = document.createElement('style');
    style.dataset.bountiful = '';
    // `.bl-paused` (Tessel's): hidden or covered stages hold every CSS animation where it is.
    style.textContent = m.FONT_CSS + m.CORE_CSS + '.bl-paused,.bl-paused *,.bl-paused *::before,.bl-paused *::after{animation-play-state:paused!important}';
    document.head.appendChild(style);
    return m;
  }).catch((e) => {
    core = null; // a failed chunk load is tried again by the next stage
    throw e;
  });
  return core;
}

export const DEFAULT_LOOK: LyricsLook = { style: 'fisheye', font: 'jakarta', background: 'auto', glow: 'music' };

/** A device's look as complete Bountiful settings. `small`: a card, so the words shrink. */
export function settingsFor(look: LyricsLook, o: { small?: boolean; glow?: boolean } = {}): Settings {
  const glow = o.glow ?? true;
  return sanitizeSettings({
    ...DEFAULT_SETTINGS,
    style: look.style,
    font: look.font,
    background: look.background,
    glowEnabled: glow && look.glow !== 'none',
    glowAnimation: look.glow === 'none' ? 'none' : look.glow,
    textScale: o.small ? 0.6 : 1,
    // Genius is never asked (no token), so the Texting style keeps one singer per side by turns.
    geniusToken: '',
  });
}

/** Styles in picker order: Fisheye and Texting first. */
export const STYLES: { id: LyricStyle; name: string; blurb: string }[] = [
  { id: 'fisheye', name: 'Fisheye', blurb: 'Words swell through a lens' },
  { id: 'chat', name: 'Texting', blurb: 'Lines arrive as messages' },
  { id: 'karaoke', name: 'Karaoke', blurb: 'Sing-along over the cover' },
  { id: 'constellation', name: 'Constellation', blurb: 'Words as stars' },
  { id: 'garden', name: 'Garden', blurb: 'Roses and vines' },
  { id: 'codestyle', name: 'Code', blurb: 'Lyrics as source code' },
  { id: 'typewriter', name: 'Typewriter', blurb: 'Inked key by key' },
  { id: 'zine', name: 'Zine', blurb: 'Photocopied lyric sheet' },
  { id: 'riso', name: 'Riso', blurb: 'Two-ink print' },
  { id: 'riot', name: 'Riot', blurb: 'Poster wall' },
  { id: 'brat', name: 'Brat', blurb: 'Flat colour, big type' },
];

export const BACKGROUNDS: { id: LyricBackground; name: string }[] = [
  { id: 'auto', name: 'Best for style' },
  { id: 'art', name: 'Frosted art' },
  { id: 'grain', name: 'Film grain' },
  { id: 'cinematic', name: 'Cinematic' },
  { id: 'ambient', name: 'Ambient' },
  { id: 'gradient', name: 'Gradient' },
  { id: 'raw', name: 'Cover' },
  { id: 'sky', name: 'Night sky' },
  { id: 'black', name: 'Black' },
];

export const GLOWS: { id: LyricGlow; name: string }[] = [
  { id: 'music', name: 'Music' },
  { id: 'orbit', name: 'Orbit' },
  { id: 'default', name: 'Breathing' },
  { id: 'idle', name: 'Still' },
  { id: 'none', name: 'Off' },
];

/** First family of each Bountiful font stack, for drawing a picker chip in its own face. */
const FAMILY_OF: Record<LyricFont, string> = {
  jakarta: 'BL Jakarta', dm: 'BL DM', serif: 'BL Serif', bagel: 'BL Bagel', shrikhand: 'BL Shrikhand', marker: 'BL Marker',
  anton: 'BL Anton', fredoka: 'BL Fredoka', gluten: 'BL Gluten', samarkan: 'BL Samarkan', electro: 'BL Electro',
  bethellen: 'BL Beth Ellen', chatfavour: 'BL Chat Favour', didoska: 'BL Didoska', bangers: 'BL Bangers', mono: 'BL Mono',
};

/** Bountiful's fonts in its own order, Plus Jakarta Sans first (it has no Geist). */
export const FONTS: { id: LyricFont; name: string; family: string }[] = (Object.keys(FONT_LABELS) as LyricFont[]).map((id) => ({
  id,
  name: FONT_LABELS[id].replace(/\s*\(.*\)$/, ''),
  family: `"${FAMILY_OF[id]}", "Plus Jakarta Sans", sans-serif`,
}));

/** Album-art wallpaper looks → the Bountiful background each one is. */
export const ALBUM_BACKGROUND: Record<Exclude<AlbumLook, 'drift'>, LyricBackground> = {
  frosted: 'art',
  grain: 'grain',
  cinematic: 'cinematic',
  ambient: 'ambient',
};

/**
 * The current cover from the host's `/art/<hash>` route (CORS + CORP, so a canvas may read it for
 * the palette), with this device's token; the PC editor's loopback route needs none.
 */
export function artUrl(hash: string | null): string | null {
  if (!hash) return null;
  if (isPcEditor()) return `/art/${encodeURIComponent(hash)}`;
  const token = typeof localStorage === 'undefined' ? '' : (localStorage.getItem(TOKEN_KEY) ?? '');
  return apiUrl(`/art/${encodeURIComponent(hash)}?token=${encodeURIComponent(token)}`);
}

/** Two vivid album colours read from the cover's pixels (Bountiful's own picker); `null` if it can't be read. */
export async function sampleArt(url: string): Promise<Palette | null> {
  const img = new Image();
  img.crossOrigin = 'anonymous';
  try {
    await new Promise<void>((resolve, reject) => {
      img.onload = () => resolve();
      img.onerror = () => reject(new Error('art failed to load'));
      img.src = url;
    });
    const canvas = document.createElement('canvas');
    canvas.width = canvas.height = 40;
    const ctx = canvas.getContext('2d', { willReadFrequently: true });
    if (!ctx) return null;
    ctx.drawImage(img, 0, 0, 40, 40);
    return paletteFromPixels(ctx.getImageData(0, 0, 40, 40).data);
  } catch {
    return null;
  }
}

/** The host's palette (3 hex colours from the cover) as a Bountiful palette, when pixels can't be read. */
export function paletteFromHost(colors: readonly string[] | null | undefined): Palette | null {
  const ok = (colors ?? []).filter((c) => /^#[0-9a-f]{6}$/i.test(c));
  return ok.length ? { primary: ok[0], secondary: ok[1] ?? ok[0] } : null;
}
