import { describe, expect, it } from 'vitest';
import type { Theme, Wallpaper } from './protocol';
import { applyTheme, CANDY, CANDY_MUTED, candySwatch, contrast, dominantColor, inkOn, fontStack, isLightColor, livePalette, mixHex, patternInk, resolveAccent, rotateHue, saturateHex, tileInk } from './theme';

const theme = (over: Partial<Theme> = {}): Theme => ({
  accent: '#7c5cff',
  accent_from: 'manual',
  text: '#f3f3f6',
  muted: '#f3f3f694',
  radius: 18,
  gap: 10,
  font: 'Plus Jakarta Sans',
  tile_style: 'glass',
  tile_opacity: 0.55,
  blur: 24,
  labels: true,
  icon_scale: 1,
  idle_minutes: 5,
  ...over,
});

const wall = (over: Partial<Wallpaper> = {}): Wallpaper => ({
  kind: 'none', live: 'aurora', album_look: 'drift', color: '#0b0b10', gradient: [], angle: 155, image: null,
  dim: 0.35, blur: 0, saturation: 1, parallax: false, ...over,
});

/** The slice of an element applyTheme touches. */
function fakeRoot() {
  const vars = new Map<string, string>();
  const attrs = new Map<string, string>();
  const el = {
    style: { setProperty: (k: string, v: string) => vars.set(k, v), removeProperty: (k: string) => vars.delete(k) },
    setAttribute: (k: string, v: string) => attrs.set(k, v),
  };
  return { el: el as unknown as HTMLElement, vars, attrs };
}

describe('applyTheme', () => {
  it('applyTheme_sets_vars', () => {
    const r = fakeRoot();
    applyTheme(theme({ accent: '#4f8dff', radius: 16, gap: 12, font: 'DM Sans', tile_opacity: 0.45, blur: 28, icon_scale: 1.2 }), r.el);
    expect(r.vars.get('--accent')).toBe('#4f8dff');
    expect(r.vars.get('--radius')).toBe('16px');
    expect(r.vars.get('--gap')).toBe('12px');
    expect(r.vars.get('--font')).toBe(fontStack('DM Sans'));
    expect(r.vars.get('--font')!.startsWith('"DM Sans"')).toBe(true);
    expect(r.vars.get('--tile-opacity')).toBe('0.45');
    expect(r.vars.get('--blur')).toBe('28px');
    expect(r.vars.get('--icon-scale')).toBe('1.2');
    expect(r.vars.get('--text')).toBe('#f3f3f6');
    expect(r.vars.get('--muted')).toBe('#f3f3f694');
  });

  it('applyTheme_clamps_and_rejects_bad_values', () => {
    const r = fakeRoot();
    applyTheme(theme({ accent: 'url(x)', radius: -4, tile_opacity: 3, blur: -1, icon_scale: 9, font: 'Geist' }), r.el);
    expect(r.vars.get('--accent')).toBe('#7c5cff');
    expect(r.vars.get('--radius')).toBe('0px');
    expect(r.vars.get('--tile-opacity')).toBe('1');
    expect(r.vars.get('--blur')).toBe('0px');
    expect(r.vars.get('--icon-scale')).toBe('2');
    // Unknown fonts fall back to the bundled default (never Geist).
    expect(r.vars.get('--font')!.startsWith('"Plus Jakarta Sans"')).toBe(true);
  });

  it('tile_style_attr', () => {
    const r = fakeRoot();
    applyTheme(theme({ tile_style: 'outline', labels: false }), r.el);
    expect(r.attrs.get('data-tile-style')).toBe('outline');
    expect(r.attrs.get('data-labels')).toBe('off');
    expect(r.attrs.get('data-scheme')).toBe('dark');
    // Paper: dark ink → a light scheme.
    applyTheme(theme({ tile_style: 'solid', text: '#1c2333', muted: '#4a5263' }), r.el);
    expect(r.attrs.get('data-tile-style')).toBe('solid');
    expect(r.attrs.get('data-labels')).toBe('on');
    expect(r.attrs.get('data-scheme')).toBe('light');
  });

  it('on_accent_ink_follows_accent_lightness', () => {
    const r = fakeRoot();
    applyTheme(theme({ accent: '#1f3a5f' }), r.el); // Paper navy
    expect(r.vars.get('--on-accent')).toBe('#ffffff');
    applyTheme(theme({ accent: '#e8e8e8' }), r.el); // Mono light grey
    expect(r.vars.get('--on-accent')).toBe('#111318');
    // Mid-lightness accents (album art / wallpaper picks land at HSL L 0.64): dark ink.
    applyTheme(theme({ accent: '#ec8a5b' }), r.el);
    expect(contrast('#ec8a5b', r.vars.get('--on-accent')!)).toBeGreaterThanOrEqual(4.5);
    applyTheme(theme({ accent: '#638de3' }), r.el);
    expect(contrast('#638de3', r.vars.get('--on-accent')!)).toBeGreaterThanOrEqual(4.5);
  });

  it('on_accent_ink_reaches_4_5_on_any_accent', () => {
    const hex = (n: number) => n.toString(16).padStart(2, '0');
    let worst = 21;
    for (let r = 0; r < 256; r += 15)
      for (let g = 0; g < 256; g += 15)
        for (let b = 0; b < 256; b += 15) {
          const fill = `#${hex(r)}${hex(g)}${hex(b)}`;
          worst = Math.min(worst, contrast(fill, inkOn(fill)));
        }
    expect(worst).toBeGreaterThanOrEqual(4.5);
    // Every hue at the derived-accent lightness (pickTint: HSL S 0.7, L 0.64).
    for (let h = 0; h < 360; h += 5) {
      const fill = hsl(h, 0.7, 0.64);
      expect(contrast(fill, inkOn(fill)), fill).toBeGreaterThanOrEqual(4.5);
    }
  });

  it('accent_overrides_win_over_manual', () => {
    expect(resolveAccent(theme(), { wallpaper: wall() })).toBe('#7c5cff');
    // Album art: the now-playing palette's most colourful swatch, else the manual accent.
    const art = resolveAccent(theme({ accent_from: 'album_art' }), { wallpaper: wall(), albumPalette: ['#101010', '#e0402a'] });
    expect(art).not.toBe('#7c5cff');
    expect(resolveAccent(theme({ accent_from: 'album_art' }), { wallpaper: wall(), albumPalette: null })).toBe('#7c5cff');
    // Wallpaper: sampled image accent, else the gradient's most colourful stop.
    expect(resolveAccent(theme({ accent_from: 'wallpaper' }), { wallpaper: wall({ kind: 'image', image: 'a.jpg' }), imageAccent: '#33aa77' })).toBe('#33aa77');
    const g = resolveAccent(theme({ accent_from: 'wallpaper' }), { wallpaper: wall({ kind: 'gradient', gradient: ['#050505', '#00d4ff'] }) });
    expect(g).not.toBe('#7c5cff');
  });
});

describe('colour helpers', () => {
  it('dominant_colour_picks_the_biggest_colourful_cluster', () => {
    // 70 % teal, 20 % red, 10 % near-black: the teal cluster wins, black is ignored.
    const px: number[] = [];
    for (let i = 0; i < 70; i++) px.push(20, 170, 160, 255);
    for (let i = 0; i < 20; i++) px.push(220, 30, 40, 255);
    for (let i = 0; i < 10; i++) px.push(4, 4, 4, 255);
    const c = dominantColor(new Uint8ClampedArray(px));
    expect(c).not.toBeNull();
    const [r, g, b] = [1, 3, 5].map((i) => parseInt(c!.slice(i, i + 2), 16));
    expect(g).toBeGreaterThan(r);
    expect(b).toBeGreaterThan(r);
  });

  it('dominant_colour_of_greys_is_null', () => {
    const px: number[] = [];
    for (let i = 0; i < 50; i++) px.push(128, 128, 128, 255);
    expect(dominantColor(new Uint8ClampedArray(px))).toBeNull();
  });

  it('light_and_saturation', () => {
    expect(isLightColor('#f2ede3')).toBe(true);
    expect(isLightColor('#1c2333')).toBe(false);
    expect(saturateHex('#808080', 2)).toBe('#808080');
    // Fully desaturated red is the grey of its own luma.
    expect(saturateHex('#ff0000', 0)).toBe('#363636');
  });
});

describe('live palette', () => {
  it('rotate_hue_and_highlight_differs_from_accent', () => {
    expect(rotateHue('#ff0000', 120)).toBe('#00ff00');
    expect(rotateHue('#808080', 90)).toBe('#808080');
    // Ember: the last gradient stop is the accent itself; the highlight must be another hue.
    const p = livePalette(
      { kind: 'live', live: 'aurora', album_look: 'drift', color: '#0b0b10', gradient: ['#1a1033', '#3b1f5e', '#7c5cff'], angle: 155, image: null, dim: 0.35, blur: 0, saturation: 1, parallax: true },
      '#7c5cff',
    );
    expect(p[3]).toBe('#7c5cff');
    expect(p[2]).not.toBe('#7c5cff');
  });
});

function hsl(h: number, s: number, l: number): string {
  const k = (n: number) => (n + h / 30) % 12;
  const a = s * Math.min(l, 1 - l);
  const f = (n: number) => l - a * Math.max(-1, Math.min(k(n) - 3, 9 - k(n), 1));
  return '#' + [f(0), f(8), f(4)].map((v) => Math.round(v * 255).toString(16).padStart(2, '0')).join('');
}

describe('tileInk', () => {
  it('custom_card_colour_keeps_its_label_readable_on_any_theme', () => {
    // The default Shutdown card is `bg = "#3a1212"`: on Paper the theme's dark ink vanished on it.
    expect(contrast('#3a1212', tileInk('#3a1212', null)!)).toBeGreaterThanOrEqual(4.5);
    expect(contrast('#f2ede3', tileInk('#f2ede3', null)!)).toBeGreaterThanOrEqual(4.5);
    // An explicit fg always wins; no custom bg = theme text (null).
    expect(tileInk('#3a1212', '#ff0000')).toBe('#ff0000');
    expect(tileInk(null, null)).toBeNull();
  });
});

describe('reference looks', () => {
  it('candy_swatches_keep_ink_and_muted_readable', () => {
    expect(CANDY.length).toBe(4);
    for (const s of CANDY) {
      expect(contrast(s.ink, s.fill), s.fill).toBeGreaterThanOrEqual(4.5);
      expect(contrast(mixHex(s.fill, s.ink, CANDY_MUTED), s.fill), s.fill).toBeGreaterThanOrEqual(4.5);
    }
  });

  it('candy_neighbours_never_share_a_colour', () => {
    for (let x = 0; x < 6; x++) {
      for (let y = 0; y < 4; y++) {
        const here = candySwatch([x, y]);
        expect(here).toBeGreaterThanOrEqual(0);
        expect(here).toBeLessThan(CANDY.length);
        expect(candySwatch([x + 1, y])).not.toBe(here);
        expect(candySwatch([x, y + 1])).not.toBe(here);
        expect(candySwatch([x + 1, y + 1])).not.toBe(here);
      }
    }
  });

  it('light_scheme_accent_ink_reads_on_light_surfaces', () => {
    const r = fakeRoot();
    // Blob: a pale peach accent on cream cards.
    applyTheme(theme({ text: '#1d1b3a', muted: '#4e4b6e', accent: '#f8b48a' }), r.el);
    const ink = r.vars.get('--accent-ink')!;
    for (const bg of ['#ffffff', '#f2ede3', '#fbf8f1']) expect(contrast(ink, bg), bg).toBeGreaterThanOrEqual(4.5);
    // Back to a dark theme: the stylesheet's own accent ink takes over again.
    applyTheme(theme(), r.el);
    expect(r.vars.has('--accent-ink')).toBe(false);
  });

  it('pattern_ink_contrasts_with_the_wallpaper', () => {
    expect(patternInk(wall({ kind: 'live', live: 'drip', color: '#1d1b3a', gradient: ['#f6f1e7'] }))).toBe('#f6f1e7');
    // A stop too close to the base colour is ignored for a contrasting fallback.
    const fb = patternInk(wall({ kind: 'live', live: 'drip', color: '#0b0b10', gradient: ['#1a1033'] }));
    expect(contrast(fb, '#0b0b10')).toBeGreaterThanOrEqual(3);
    expect(contrast(patternInk(wall({ color: '#f4efe4', gradient: [] })), '#f4efe4')).toBeGreaterThanOrEqual(3);
  });
});
