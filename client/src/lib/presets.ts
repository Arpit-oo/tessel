/**
 * The thirteen built-in looks, mirrored from crates/tessel-core/src/theme.rs (`preset` and
 * `preset_wallpaper`) for the Customise sheet only: preset thumbnails and the instant preview
 * while a tap is saving. The host stays the authority — the resolved look always comes back in
 * the snapshot. customise.test.ts `preset_mirror_matches_the_host` reads theme.rs and fails
 * when the two drift apart.
 *
 * Also the other looks a preset tap can apply: the 24 Omarchy themes bundled with the host
 * (`omarchy-<slug>`, from omarchy.json, which crates/tessel-core/tests/omarchy.rs generates and
 * checks), and the Omarchy themes imported on this host (`imported-<slug>`, from the snapshot:
 * the Customise sheet hands them over with `setImported`).
 */
import omarchyLooks from './omarchy.json';
import type { ImportedTheme, Theme, Wallpaper } from './protocol';

export type PresetName = 'ember' | 'midnight' | 'synth' | 'paper' | 'moss' | 'mono' | 'ink' | 'candy' | 'arcade' | 'blob' | 'album' | 'vinyl' | 'grimoire';

export interface Preset<N extends string = PresetName> {
  name: N;
  label: string;
  /** One line under the thumbnail. */
  blurb: string;
  /** Every theme key (a preset applies fully). */
  theme: Theme;
  /** The preset's default wallpaper (keys the host sets; the rest stay at their defaults). */
  wallpaper: Pick<Wallpaper, 'kind' | 'color' | 'gradient' | 'dim'> & { live?: Wallpaper['live']; angle?: number; image?: string | null; album_look?: Wallpaper['album_look'] };
}

type Look = Pick<Theme, 'accent' | 'text' | 'muted' | 'radius' | 'gap' | 'font' | 'tile_style' | 'tile_opacity' | 'blur'>;

const full = (l: Look): Theme => ({ ...l, accent_from: 'manual', labels: true, icon_scale: 1, idle_minutes: 5 });

export const PRESETS: readonly Preset[] = [
  {
    name: 'ember',
    label: 'Ember',
    blurb: 'Warm violet glow',
    theme: full({ accent: '#7c5cff', text: '#f3f3f6', muted: '#f3f3f694', radius: 18, gap: 10, font: 'Plus Jakarta Sans', tile_style: 'glass', tile_opacity: 0.55, blur: 24 }),
    wallpaper: { kind: 'live', live: 'aurora', color: '#0b0b10', gradient: ['#1a1033', '#3b1f5e', '#7c5cff'], dim: 0.35 },
  },
  {
    name: 'midnight',
    label: 'Midnight',
    blurb: 'Cool blue-black',
    theme: full({ accent: '#4f8dff', text: '#e8eefc', muted: '#e8eefc99', radius: 16, gap: 10, font: 'DM Sans', tile_style: 'glass', tile_opacity: 0.45, blur: 28 }),
    wallpaper: { kind: 'live', live: 'orbs', color: '#05070f', gradient: ['#05070f', '#0d1838', '#1d3a7a'], dim: 0.3 },
  },
  {
    name: 'synth',
    label: 'Synth',
    blurb: 'Neon magenta and cyan',
    theme: full({ accent: '#ff3dcd', text: '#fdf0ff', muted: '#fdf0ff99', radius: 12, gap: 12, font: 'Space Grotesk', tile_style: 'glass', tile_opacity: 0.4, blur: 20 }),
    wallpaper: { kind: 'live', live: 'grain', color: '#12002b', gradient: ['#12002b', '#5a0a6e', '#00d4ff'], dim: 0.3 },
  },
  {
    name: 'paper',
    label: 'Paper',
    blurb: 'Light, with ink accents',
    theme: full({ accent: '#1f3a5f', text: '#1c2333', muted: '#4a5263', radius: 10, gap: 12, font: 'DM Sans', tile_style: 'solid', tile_opacity: 0.92, blur: 0 }),
    wallpaper: { kind: 'color', color: '#f2ede3', gradient: [], dim: 0 },
  },
  {
    name: 'moss',
    label: 'Moss',
    blurb: 'Deep forest green',
    theme: full({ accent: '#6fcf8a', text: '#eef5ec', muted: '#eef5ec94', radius: 20, gap: 12, font: 'Plus Jakarta Sans', tile_style: 'glass', tile_opacity: 0.5, blur: 24 }),
    wallpaper: { kind: 'gradient', color: '#0b1a12', gradient: ['#07130d', '#14301f', '#2a5a3c'], dim: 0.25 },
  },
  {
    name: 'mono',
    label: 'Mono',
    blurb: 'Pure greys, outlines',
    theme: full({ accent: '#e8e8e8', text: '#f0f0f0', muted: '#f0f0f08a', radius: 6, gap: 8, font: 'JetBrains Mono', tile_style: 'outline', tile_opacity: 0, blur: 0 }),
    wallpaper: { kind: 'color', color: '#0e0e0e', gradient: [], dim: 0 },
  },
  {
    name: 'ink',
    label: 'Ink',
    blurb: 'Black ink on cream, sticker cards',
    theme: full({ accent: '#111111', text: '#111111', muted: '#55504a', radius: 26, gap: 14, font: 'Space Grotesk', tile_style: 'ink', tile_opacity: 0.6, blur: 0 }),
    wallpaper: { kind: 'live', live: 'sparkle', color: '#f4efe4', gradient: ['#111111'], dim: 0 },
  },
  {
    name: 'candy',
    label: 'Candy',
    blurb: 'Coral, teal and sunflower blocks',
    theme: full({ accent: '#1b6f64', text: '#22101a', muted: '#6a3a50', radius: 28, gap: 14, font: 'Plus Jakarta Sans', tile_style: 'candy', tile_opacity: 1, blur: 0 }),
    wallpaper: { kind: 'gradient', color: '#f6d0e0', gradient: ['#fbe3ee', '#f6d0e0', '#f2c6da'], dim: 0 },
  },
  {
    name: 'arcade',
    label: 'Arcade',
    blurb: 'Wine-dark, hot red glow',
    theme: full({ accent: '#ff4d5e', text: '#fff1ec', muted: '#fff1eca1', radius: 22, gap: 12, font: 'DM Sans', tile_style: 'glow', tile_opacity: 0.9, blur: 0 }),
    wallpaper: { kind: 'gradient', color: '#24080c', gradient: ['#24080c', '#3b0f16', '#5c1621'], dim: 0.1 },
  },
  {
    name: 'blob',
    label: 'Blob',
    blurb: 'Cream drips over navy, peach',
    theme: full({ accent: '#f8b48a', text: '#1d1b3a', muted: '#4e4b6e', radius: 24, gap: 14, font: 'DM Sans', tile_style: 'ink', tile_opacity: 1, blur: 0 }),
    wallpaper: { kind: 'live', live: 'drip', color: '#1d1b3a', gradient: ['#f6f1e7'], dim: 0 },
  },
  {
    name: 'album',
    label: 'Album',
    blurb: 'Frosted cover of the song playing',
    theme: { ...full({ accent: '#ffb86b', text: '#fbf7f2', muted: '#fbf7f29e', radius: 24, gap: 12, font: 'Plus Jakarta Sans', tile_style: 'glass', tile_opacity: 0.38, blur: 28 }), accent_from: 'album_art' },
    wallpaper: { kind: 'album_art', album_look: 'frosted', color: '#0c0b10', gradient: [], dim: 0.28 },
  },
  {
    name: 'vinyl',
    label: 'Vinyl',
    blurb: 'Cover colours under film grain',
    theme: { ...full({ accent: '#e9c46a', text: '#fff8ec', muted: '#fff8eca3', radius: 14, gap: 10, font: 'Space Grotesk', tile_style: 'glass', tile_opacity: 0.5, blur: 18 }), accent_from: 'album_art' },
    wallpaper: { kind: 'album_art', album_look: 'grain', color: '#14100c', gradient: [], dim: 0.32 },
  },
  {
    name: 'grimoire',
    label: 'Grimoire',
    blurb: 'Black grimoire, gold trim',
    theme: full({ accent: '#e8b84a', text: '#f6ecd0', muted: '#f6ecd0a3', radius: 14, gap: 12, font: 'Space Grotesk', tile_style: 'glow', tile_opacity: 0.9, blur: 0 }),
    wallpaper: { kind: 'live', live: 'sparkle', color: '#070a08', gradient: ['#c9a227'], dim: 0 },
  },
];

/** The Omarchy themes bundled with the host, as presets `omarchy-<slug>` (host order). */
export const OMARCHY_PRESETS: readonly Preset<string>[] = omarchyLooks as unknown as Preset<string>[];

/** An imported theme as a preset (its first background, if any, is its thumbnail). */
export function importedPreset(t: ImportedTheme): Preset<string> {
  const w = t.wallpaper;
  return {
    name: t.name,
    label: t.label,
    blurb: t.backgrounds.length === 1 ? '1 background' : `${t.backgrounds.length} backgrounds`,
    theme: t.theme,
    wallpaper: { kind: w.kind, live: w.live, color: w.color, gradient: w.gradient, dim: w.dim, angle: w.angle, image: w.image },
  };
}

let imported: readonly Preset<string>[] = [];

/** The imported themes the latest snapshot lists (Customise calls this on every snapshot). */
export function setImported(list: readonly ImportedTheme[] | undefined): readonly Preset<string>[] {
  imported = (list ?? []).map(importedPreset);
  return imported;
}

export function presetByName(name: string): Preset<string> | undefined {
  return PRESETS.find((p) => p.name === name) ?? OMARCHY_PRESETS.find((p) => p.name === name) ?? imported.find((p) => p.name === name);
}

/** The preset whose look the resolved theme still is (accent, font, style, radius), if any. */
export function matchPreset(t: Theme): string | null {
  const same = (p: Preset<string>) =>
    p.theme.accent.toLowerCase() === t.accent.toLowerCase()
    && p.theme.font === t.font
    && p.theme.tile_style === t.tile_style
    && p.theme.radius === t.radius
    && p.theme.text.toLowerCase() === t.text.toLowerCase();
  const hit = PRESETS.find(same) ?? imported.find(same) ?? OMARCHY_PRESETS.find(same);
  return hit?.name ?? null;
}
