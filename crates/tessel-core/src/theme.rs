//! Theme presets and theme resolution (`[theme]` in `tessel.toml` and `[devices.<name>.theme]`).
use crate::wallpaper::{LiveKind, WallKind, WallpaperLayer};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Built-in preset names, in display order.
pub const PRESETS: [&str; 13] = ["ember", "midnight", "synth", "paper", "moss", "mono", "ink", "candy", "arcade", "blob", "album", "vinyl", "grimoire"];

/// Presets whose background is the playing song's cover and whose accent follows its colours
/// (the manual accent is only the fallback while nothing plays).
pub const ALBUM_PRESETS: [&str; 2] = ["album", "vinyl"];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AccentFrom { #[default] Manual, Wallpaper, AlbumArt }

/// How cards are drawn. `ink`: a flat fill with a thick outline and a hard offset shadow in the
/// text colour (a sticker). `candy`: solid blocks cycling through four pastel colours, each with
/// its own readable ink. `glow`: a solid fill tinted by the accent with a soft accent glow.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TileStyleKind { #[default] Glass, Solid, Outline, Minimal, Ink, Candy, Glow }

/// One scope's `[theme]` table. Every key is optional: the layer is "its preset's values, then
/// its explicit keys".
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ThemeLayer {
    /// Starting point; explicit keys in the same table override it.
    /// One of: ember, midnight, synth, paper, moss, mono, ink, candy, arcade, blob, album, vinyl,
    /// grimoire; a bundled
    /// Omarchy theme `omarchy-<slug>` (tokyo-night, nord, ...); or an imported Omarchy theme
    /// `imported-<slug>` (the file `themes/<slug>.toml` in the config dir).
    #[schemars(regex(pattern = r"^(ember|midnight|synth|paper|moss|mono|ink|candy|arcade|blob|album|vinyl|grimoire|omarchy-(anduril-bluechip|catppuccin|catppuccin-latte|ethereal|everforest|flexoki-light|gruvbox|hackerman|jade-horse|kanagawa|last-horizon|lumon|lupine|matte-black|miasma|nord|retro-82|ristretto|rose-pine|solitude|starship|tokyo-night|vantablack|white)|imported-[a-z0-9]+(-[a-z0-9]+)*)$"))]
    pub preset: Option<String>,
    pub accent: Option<String>,
    pub accent_from: Option<AccentFrom>,
    /// Main text colour (CSS colour, e.g. `#f3f3f6`).
    pub text: Option<String>,
    /// Secondary text colour (captions, hints).
    pub muted: Option<String>,
    pub radius: Option<u32>,
    pub gap: Option<u32>,
    /// One of the bundled fonts: Plus Jakarta Sans, DM Sans, Space Grotesk, JetBrains Mono.
    pub font: Option<String>,
    pub tile_style: Option<TileStyleKind>,
    /// Tile background opacity, 0..1.
    pub tile_opacity: Option<f32>,
    /// Backdrop blur in px for glass tiles.
    pub blur: Option<u32>,
    pub labels: Option<bool>,
    pub icon_scale: Option<f32>,
    pub idle_minutes: Option<u32>,
}

/// Fully resolved theme sent to clients.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Theme {
    pub accent: String,
    pub accent_from: AccentFrom,
    pub text: String,
    pub muted: String,
    pub radius: u32,
    pub gap: u32,
    pub font: String,
    pub tile_style: TileStyleKind,
    pub tile_opacity: f32,
    pub blur: u32,
    pub labels: bool,
    pub icon_scale: f32,
    pub idle_minutes: u32,
}

impl Default for Theme {
    /// Today's look (before presets existed).
    fn default() -> Self {
        Theme {
            accent: "#7c5cff".into(),
            accent_from: AccentFrom::Manual,
            // client/src/styles/theme.css: --text #f3f3f6, --muted = --text at 58% alpha.
            text: "#f3f3f6".into(),
            muted: "#f3f3f694".into(),
            radius: 18,
            gap: 10,
            font: "Plus Jakarta Sans".into(),
            tile_style: TileStyleKind::Glass,
            tile_opacity: 0.55,
            blur: 24,
            labels: true,
            icon_scale: 1.0,
            idle_minutes: 5,
        }
    }
}

/// `[accent, text, muted]` colours of a preset.
type Colors<'a> = [&'a str; 3];

fn layer(
    [accent, text, muted]: Colors, radius: u32, gap: u32, font: &str, tile_style: TileStyleKind,
    tile_opacity: f32, blur: u32,
) -> ThemeLayer {
    ThemeLayer {
        preset: None,
        accent: Some(accent.into()),
        accent_from: Some(AccentFrom::Manual),
        text: Some(text.into()),
        muted: Some(muted.into()),
        radius: Some(radius),
        gap: Some(gap),
        font: Some(font.into()),
        tile_style: Some(tile_style),
        tile_opacity: Some(tile_opacity),
        blur: Some(blur),
        labels: Some(true),
        icon_scale: Some(1.0),
        idle_minutes: Some(5),
    }
}

/// A preset's full theme (every key set), or `None` for an unknown name. Covers the built-in
/// presets and the bundled Omarchy themes (`omarchy-<slug>`); imported themes live in the config
/// ([`crate::Config::preset_theme`]).
pub fn preset(name: &str) -> Option<ThemeLayer> {
    use TileStyleKind::*;
    if let Some(b) = crate::omarchy::builtin(name) {
        return Some(b.theme.clone());
    }
    let mut l = match name {
        "ember" => layer(["#7c5cff", "#f3f3f6", "#f3f3f694"], 18, 10, "Plus Jakarta Sans", Glass, 0.55, 24),
        "midnight" => layer(["#4f8dff", "#e8eefc", "#e8eefc99"], 16, 10, "DM Sans", Glass, 0.45, 28),
        "synth" => layer(["#ff3dcd", "#fdf0ff", "#fdf0ff99"], 12, 12, "Space Grotesk", Glass, 0.4, 20),
        // Ink on paper: text ~13:1, muted ~7:1 on the #f2ede3 wallpaper.
        "paper" => layer(["#1f3a5f", "#1c2333", "#4a5263"], 10, 12, "DM Sans", Solid, 0.92, 0),
        "moss" => layer(["#6fcf8a", "#eef5ec", "#eef5ec94"], 20, 12, "Plus Jakarta Sans", Glass, 0.5, 24),
        "mono" => layer(["#e8e8e8", "#f0f0f0", "#f0f0f08a"], 6, 8, "JetBrains Mono", Outline, 0.0, 0),
        // Black ink on cream paper, sticker cards. Text ~16:1, muted ~7:1 on #f4efe4.
        "ink" => layer(["#111111", "#111111", "#55504a"], 26, 14, "Space Grotesk", Ink, 0.6, 0),
        // Pastel blocks on pink. Cards pick their own ink (client lib/theme.ts CANDY); this text
        // is for the wallpaper: ~11:1, muted ~5.9:1 on the darkest pink stop.
        "candy" => layer(["#1b6f64", "#22101a", "#6a3a50"], 28, 14, "Plus Jakarta Sans", Candy, 1.0, 0),
        // Wine-dark gaming dashboard, red-coral glow. Text >= 12:1, muted >= 5.5:1 on every stop.
        "arcade" => layer(["#ff4d5e", "#fff1ec", "#fff1eca1"], 22, 12, "DM Sans", Glow, 0.9, 0),
        // Cream sticker cards on navy under cream drips. Navy text: the top bar sits on the
        // drips' cream band (~14.7:1, muted ~7.3:1), the rest on cream cards.
        "blob" => layer(["#f8b48a", "#1d1b3a", "#4e4b6e"], 24, 14, "DM Sans", Ink, 1.0, 0),
        // The playing cover, frosted, behind glass cards; accent from the cover's colours.
        "album" => layer(["#ffb86b", "#fbf7f2", "#fbf7f29e"], 24, 12, "Plus Jakarta Sans", Glass, 0.38, 28),
        // The cover's colours under film grain, warm sleeve-like cards.
        "vinyl" => layer(["#e9c46a", "#fff8ec", "#fff8eca3"], 14, 10, "Space Grotesk", Glass, 0.5, 18),
        // Black grimoire, gold trim: gold-glow cards over gold sparkles on near-black green.
        // Text ~16:1, muted ~10:1 on the wallpaper.
        "grimoire" => layer(["#e8b84a", "#f6ecd0", "#f6ecd0a3"], 14, 12, "Space Grotesk", Glow, 0.9, 0),
        _ => return None,
    };
    if ALBUM_PRESETS.contains(&name) {
        l.accent_from = Some(AccentFrom::AlbumArt);
    }
    Some(l)
}

fn wall(kind: WallKind, live: Option<LiveKind>, color: Option<&str>, gradient: &[&str], dim: f32) -> WallpaperLayer {
    WallpaperLayer {
        kind: Some(kind),
        live,
        color: color.map(Into::into),
        gradient: (!gradient.is_empty()).then(|| gradient.iter().map(|c| c.to_string()).collect()),
        dim: Some(dim),
        blur: Some(0),
        saturation: Some(1.0),
        parallax: Some(true),
        ..Default::default()
    }
}

/// A preset's default wallpaper, or `None` for an unknown name (built-in presets and bundled
/// Omarchy themes, as [`preset`]).
pub fn preset_wallpaper(name: &str) -> Option<WallpaperLayer> {
    use WallKind::{AlbumArt, Color, Gradient, Live};
    if let Some(b) = crate::omarchy::builtin(name) {
        return Some(b.wallpaper.clone());
    }
    let mut w = match name {
        "ember" => wall(Live, Some(LiveKind::Aurora), Some("#0b0b10"), &["#1a1033", "#3b1f5e", "#7c5cff"], 0.35),
        "midnight" => wall(Live, Some(LiveKind::Orbs), Some("#05070f"), &["#05070f", "#0d1838", "#1d3a7a"], 0.3),
        "synth" => wall(Live, Some(LiveKind::Grain), Some("#12002b"), &["#12002b", "#5a0a6e", "#00d4ff"], 0.3),
        "paper" => wall(Color, None, Some("#f2ede3"), &[], 0.0),
        "moss" => wall(Gradient, None, Some("#0b1a12"), &["#07130d", "#14301f", "#2a5a3c"], 0.25),
        "mono" => wall(Color, None, Some("#0e0e0e"), &[], 0.0),
        "ink" => wall(Live, Some(LiveKind::Sparkle), Some("#f4efe4"), &["#111111"], 0.0),
        "candy" => wall(Gradient, None, Some("#f6d0e0"), &["#fbe3ee", "#f6d0e0", "#f2c6da"], 0.0),
        "arcade" => wall(Gradient, None, Some("#24080c"), &["#24080c", "#3b0f16", "#5c1621"], 0.1),
        "blob" => wall(Live, Some(LiveKind::Drip), Some("#1d1b3a"), &["#f6f1e7"], 0.0),
        "album" => wall(AlbumArt, None, Some("#0c0b10"), &[], 0.28),
        "vinyl" => wall(AlbumArt, None, Some("#14100c"), &[], 0.32),
        "grimoire" => wall(Live, Some(LiveKind::Sparkle), Some("#070a08"), &["#c9a227"], 0.0),
        _ => return None,
    };
    w.album_look = match name {
        "album" => Some(crate::wallpaper::AlbumLook::Frosted),
        "vinyl" => Some(crate::wallpaper::AlbumLook::Grain),
        _ => w.album_look,
    };
    Some(w)
}

/// A layer over the defaults (a preset's full look as clients see it).
pub fn theme_of(l: &ThemeLayer) -> Theme {
    let mut t = Theme::default();
    apply(&mut t, l);
    t
}

fn apply(t: &mut Theme, l: &ThemeLayer) {
    if let Some(a) = &l.accent { t.accent = a.clone(); }
    if let Some(v) = l.accent_from { t.accent_from = v; }
    if let Some(v) = &l.text { t.text = v.clone(); }
    if let Some(v) = &l.muted { t.muted = v.clone(); }
    if let Some(v) = l.radius { t.radius = v; }
    if let Some(v) = l.gap { t.gap = v; }
    if let Some(v) = &l.font { t.font = v.clone(); }
    if let Some(v) = l.tile_style { t.tile_style = v; }
    if let Some(v) = l.tile_opacity { t.tile_opacity = v; }
    if let Some(v) = l.blur { t.blur = v; }
    if let Some(v) = l.labels { t.labels = v; }
    if let Some(v) = l.icon_scale { t.icon_scale = v; }
    if let Some(v) = l.idle_minutes { t.idle_minutes = v; }
}

/// Defaults, then per layer (global, then device): its preset's values, then its explicit keys.
/// Unknown preset names are ignored here (validation rejects them at load).
pub fn resolve_theme(global: &ThemeLayer, device: Option<&ThemeLayer>) -> Theme {
    resolve_theme_with(global, device, preset)
}

/// [`resolve_theme`] with presets looked up by `lookup` (built-ins plus a config's imported themes).
pub fn resolve_theme_with(global: &ThemeLayer, device: Option<&ThemeLayer>, lookup: impl Fn(&str) -> Option<ThemeLayer>) -> Theme {
    let mut t = Theme::default();
    for l in std::iter::once(global).chain(device) {
        if let Some(p) = l.preset.as_deref().and_then(&lookup) {
            apply(&mut t, &p);
        }
        apply(&mut t, l);
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ember_is_todays_look() {
        let ember = resolve_theme(&ThemeLayer { preset: Some("ember".into()), ..Default::default() }, None);
        assert_eq!(ember, Theme::default());
    }

    #[test]
    fn explicit_keys_override_preset_in_same_layer() {
        let l = ThemeLayer { preset: Some("mono".into()), radius: Some(30), ..Default::default() };
        let t = resolve_theme(&l, None);
        assert_eq!((t.radius, t.tile_style), (30, TileStyleKind::Outline));
    }

    #[test]
    fn device_explicit_beats_global_preset() {
        let g = ThemeLayer { preset: Some("paper".into()), ..Default::default() };
        let d = ThemeLayer { gap: Some(3), ..Default::default() };
        let t = resolve_theme(&g, Some(&d));
        assert_eq!((t.gap, t.tile_style), (3, TileStyleKind::Solid));
    }

    #[test]
    fn presets_have_distinct_accents() {
        let mut a: Vec<String> = PRESETS.iter().map(|p| preset(p).unwrap().accent.unwrap()).collect();
        a.sort();
        a.dedup();
        assert_eq!(a.len(), PRESETS.len());
    }
}
