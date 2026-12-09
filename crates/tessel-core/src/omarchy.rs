//! Omarchy themes (omarchy.org): their palettes and how a palette becomes a Tessel look.
//!
//! An Omarchy theme describes its colours in `colors.toml` (newer themes) or, in older themes,
//! only in `alacritty.toml`. [`Palette`] reads either; [`look`] turns a palette into a full
//! [`ThemeLayer`] and [`WallpaperLayer`], keeping text and muted text at >= 4.5:1 on cards and
//! on the bare wallpaper.
//!
//! The 24 themes that ship with Omarchy are bundled (`omarchy/<slug>.toml`, copied from
//! basecamp/omarchy, MIT) and resolve as presets named `omarchy-<slug>`. Themes imported from a
//! git URL are saved as `themes/<slug>.toml` in the config dir ([`ImportedTheme`]) and resolve as
//! presets named `imported-<slug>`.
use crate::color::{contrast, is_light, mix, normalize};
use crate::theme::{AccentFrom, ThemeLayer, TileStyleKind};
use crate::wallpaper::{WallKind, WallpaperLayer};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// Preset-name prefix of a bundled Omarchy theme.
pub const BUILTIN_PREFIX: &str = "omarchy-";
/// Preset-name prefix of an imported theme.
pub const IMPORTED_PREFIX: &str = "imported-";
/// Longest slug of an imported theme.
pub const MAX_SLUG: usize = 48;

/// The palette keys Omarchy's `colors.toml` uses (plus `color0`..`color15`).
const KEYS: [&str; 31] = [
    "accent", "selection", "muted", "background", "dark_background", "darker_background", "lighter_background",
    "foreground", "dark_foreground", "light_foreground", "bright_foreground", "cursor", "red", "yellow", "orange",
    "green", "cyan", "blue", "magenta", "brown", "white", "black", "bright_red", "bright_yellow", "bright_green",
    "bright_cyan", "bright_blue", "bright_magenta", "bright_white", "bright_black", "bright_orange",
];

/// An Omarchy palette: `mode` and colours by Omarchy key, each lower-case `#rrggbb`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Palette {
    /// `"dark"` or `"light"`; `None` = decide from the background.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    #[serde(flatten)]
    pub colors: BTreeMap<String, String>,
}

fn known_key(k: &str) -> bool {
    KEYS.contains(&k) || k.strip_prefix("color").and_then(|n| n.parse::<u8>().ok()).is_some_and(|n| n < 16)
}

/// `#rrggbb`, `0xrrggbb` or `rrggbb` → `#rrggbb`.
fn colour(v: &toml::Value) -> Option<String> {
    let s = v.as_str()?.trim();
    let s = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")).map(|h| format!("#{h}")).unwrap_or_else(|| s.to_string());
    let s = if s.starts_with('#') { s } else { format!("#{s}") };
    normalize(&s)
}

impl Palette {
    /// Parse Omarchy's `colors.toml`. Unknown keys and non-colour values are ignored.
    pub fn from_colors_toml(text: &str) -> Result<Palette, String> {
        let t: toml::Table = toml::from_str(text).map_err(|e| format!("colors.toml: {}", e.message()))?;
        let mut p = Palette::default();
        for (k, v) in &t {
            if k == "mode" {
                p.mode = v.as_str().map(|m| m.trim().to_ascii_lowercase()).filter(|m| m == "dark" || m == "light");
            } else if known_key(k) {
                if let Some(c) = colour(v) {
                    p.colors.insert(k.clone(), c);
                }
            }
        }
        p.check("colors.toml")
    }

    /// Parse an Alacritty colour scheme (`[colors.primary]`, `[colors.normal]`, `[colors.bright]`,
    /// `[colors.selection]`), as older Omarchy themes carry it in `alacritty.toml`.
    pub fn from_alacritty_toml(text: &str) -> Result<Palette, String> {
        let t: toml::Table = toml::from_str(text).map_err(|e| format!("alacritty.toml: {}", e.message()))?;
        let mut p = Palette::default();
        let Some(colors) = t.get("colors").and_then(|v| v.as_table()) else {
            return Err("alacritty.toml has no [colors] table".into());
        };
        let sub = |name: &str| colors.get(name).and_then(|v| v.as_table());
        let mut put = |key: &str, v: Option<&toml::Value>| {
            if let Some(c) = v.and_then(colour) {
                p.colors.insert(key.to_string(), c);
            }
        };
        if let Some(pr) = sub("primary") {
            put("background", pr.get("background"));
            put("foreground", pr.get("foreground"));
            put("bright_foreground", pr.get("bright_foreground"));
            put("dark_foreground", pr.get("dim_foreground"));
        }
        const ANSI: [&str; 8] = ["black", "red", "green", "yellow", "blue", "magenta", "cyan", "white"];
        if let Some(n) = sub("normal") {
            for (i, c) in ANSI.iter().enumerate() {
                put(c, n.get(*c));
                put(&format!("color{i}"), n.get(*c));
            }
        }
        if let Some(b) = sub("bright") {
            for (i, c) in ANSI.iter().enumerate() {
                put(&format!("bright_{c}"), b.get(*c));
                put(&format!("color{}", i + 8), b.get(*c));
            }
        }
        if let Some(s) = sub("selection") {
            put("selection", s.get("background"));
        }
        p.check("alacritty.toml")
    }

    fn check(self, file: &str) -> Result<Palette, String> {
        if !self.colors.contains_key("background") && !self.colors.contains_key("foreground") {
            return Err(format!("{file} has no background or foreground colour"));
        }
        Ok(self)
    }

    fn get(&self, k: &str) -> Option<&str> {
        self.colors.get(k).map(String::as_str)
    }

    fn first(&self, keys: &[&str]) -> Option<&str> {
        keys.iter().find_map(|k| self.get(k))
    }

    /// `mode = "light"`, or (without a mode) a light background.
    pub fn is_light(&self) -> bool {
        match self.mode.as_deref() {
            Some("light") => true,
            Some("dark") => false,
            _ => self.get("background").is_some_and(is_light),
        }
    }
}

/// `start` mixed towards `toward` in small steps until `ok` holds (or `toward` itself).
fn nudge(start: &str, toward: &str, ok: impl Fn(&str) -> bool) -> String {
    for i in 0..=40 {
        let c = mix(start, toward, i as f64 / 40.0);
        if ok(&c) {
            return c;
        }
    }
    toward.to_string()
}

/// Glass card fill per scheme (client styles/theme.css `--glass-rgb`).
const CARD_DARK: &str = "#101018";
const CARD_LIGHT: &str = "#ffffff";

/// Minimum contrast for text and muted text, on cards and on the bare wallpaper.
pub const MIN_CONTRAST: f64 = 4.5;

/// The surfaces text sits on: each wallpaper stop, and a glass card at `opacity` over it.
pub fn surfaces(stops: &[String], light: bool, opacity: f32) -> Vec<String> {
    let card = if light { CARD_LIGHT } else { CARD_DARK };
    stops.iter().flat_map(|s| [s.clone(), mix(s, card, opacity as f64)]).collect()
}

/// A palette as a Tessel look: every theme key, and a wallpaper. Without `image` the wallpaper is a
/// gradient from the palette (dark: darker background → background → an accent glow; light:
/// background → dark background → a faint accent glow); with `image` (a stored wallpaper file) it
/// is that picture, the gradient kept for when the user switches back.
///
/// Text is the palette's foreground, mixed towards white (dark) or black (light) only as far as
/// needed for 4.5:1 on every gradient stop and every card over it; muted text starts from
/// `dark_foreground` (else foreground half-way to the background) and is mixed towards the text
/// until it reads too. Dark themes keep light text (the client picks its scheme from the text).
pub fn look(p: &Palette, image: Option<&str>) -> (ThemeLayer, WallpaperLayer) {
    let light = p.is_light();
    let bg = p.get("background").map(str::to_string).unwrap_or_else(|| if light { "#fafafa".into() } else { "#16161e".into() });
    let accent = p
        .first(&["accent", "blue", "bright_blue", "cyan", "magenta", "green"])
        .map(str::to_string)
        .unwrap_or_else(|| if light { "#3a5ccc".into() } else { "#7aa2f7".into() });
    let fg = p
        .first(&["foreground", "bright_foreground", "light_foreground", "color7", "color15"])
        .map(str::to_string)
        .unwrap_or_else(|| if light { "#1a1a1a".into() } else { "#e6e6e6".into() });

    let stops: Vec<String> = if light {
        let dark = p.get("dark_background").map(str::to_string).unwrap_or_else(|| mix(&bg, "#000000", 0.05));
        vec![bg.clone(), dark, mix(&bg, &accent, 0.14)]
    } else {
        let darker = p.get("darker_background").map(str::to_string).unwrap_or_else(|| mix(&bg, "#000000", 0.35));
        vec![darker, bg.clone(), mix(&bg, &accent, 0.22)]
    };
    let opacity: f32 = match (light, image.is_some()) {
        (false, false) => 0.55,
        (false, true) => 0.62,
        (true, false) => 0.7,
        (true, true) => 0.8,
    };
    let on = surfaces(&stops, light, opacity);
    let reads = |c: &str| on.iter().all(|s| contrast(c, s) >= MIN_CONTRAST);
    let ink = if light { "#000000" } else { "#ffffff" };
    let text = nudge(&fg, ink, |c| reads(c) && is_light(c) != light);
    let seed = p
        .get("dark_foreground")
        .filter(|d| contrast(d, &bg) > 1.5 && is_light(d) == is_light(&text))
        .map(str::to_string)
        .unwrap_or_else(|| mix(&text, &bg, 0.45));
    let muted = nudge(&seed, &text, reads);

    let theme = ThemeLayer {
        preset: None,
        accent: Some(accent),
        accent_from: Some(AccentFrom::Manual),
        text: Some(text),
        muted: Some(muted),
        radius: Some(10),
        gap: Some(10),
        font: Some("JetBrains Mono".into()),
        tile_style: Some(TileStyleKind::Glass),
        tile_opacity: Some(opacity),
        blur: Some(16),
        labels: Some(true),
        icon_scale: Some(1.0),
        idle_minutes: Some(5),
    };
    let wallpaper = WallpaperLayer {
        kind: Some(if image.is_some() { WallKind::Image } else { WallKind::Gradient }),
        color: Some(bg),
        gradient: Some(stops),
        angle: Some(155),
        image: image.map(str::to_string),
        dim: Some(if image.is_some() && !light { 0.3 } else { 0.0 }),
        blur: Some(0),
        saturation: Some(1.0),
        parallax: Some(true),
        ..Default::default()
    };
    (theme, wallpaper)
}

/// The themes that ship with Omarchy: `(slug, label)`, in display order.
pub const BUILTINS: [(&str, &str); 24] = [
    ("tokyo-night", "Tokyo Night"),
    ("catppuccin", "Catppuccin"),
    ("catppuccin-latte", "Catppuccin Latte"),
    ("ethereal", "Ethereal"),
    ("everforest", "Everforest"),
    ("flexoki-light", "Flexoki Light"),
    ("gruvbox", "Gruvbox"),
    ("hackerman", "Hackerman"),
    ("jade-horse", "Jade Horse"),
    ("kanagawa", "Kanagawa"),
    ("last-horizon", "Last Horizon"),
    ("lumon", "Lumon"),
    ("lupine", "Lupine"),
    ("matte-black", "Matte Black"),
    ("miasma", "Miasma"),
    ("nord", "Nord"),
    ("retro-82", "Retro 82"),
    ("ristretto", "Ristretto"),
    ("rose-pine", "Rosé Pine"),
    ("solitude", "Solitude"),
    ("starship", "Starship"),
    ("anduril-bluechip", "Anduril Bluechip"),
    ("vantablack", "Vantablack"),
    ("white", "White"),
];

/// A bundled theme's `colors.toml`.
pub fn builtin_colors(slug: &str) -> Option<&'static str> {
    macro_rules! files {
        ($($s:literal),*) => {
            match slug {
                $($s => Some(include_str!(concat!("../omarchy/", $s, ".toml"))),)*
                _ => None,
            }
        };
    }
    files!(
        "anduril-bluechip", "catppuccin", "catppuccin-latte", "ethereal", "everforest", "flexoki-light", "gruvbox",
        "hackerman", "jade-horse", "kanagawa", "last-horizon", "lumon", "lupine", "matte-black", "miasma", "nord",
        "retro-82", "ristretto", "rose-pine", "solitude", "starship", "tokyo-night", "vantablack", "white"
    )
}

/// A bundled theme, resolved once.
pub struct Builtin {
    pub name: String,
    pub slug: &'static str,
    pub label: &'static str,
    pub light: bool,
    pub theme: ThemeLayer,
    pub wallpaper: WallpaperLayer,
}

/// Every bundled theme, in [`BUILTINS`] order.
pub fn builtins() -> &'static [Builtin] {
    static ALL: OnceLock<Vec<Builtin>> = OnceLock::new();
    ALL.get_or_init(|| {
        BUILTINS
            .iter()
            .map(|&(slug, label)| {
                let p = Palette::from_colors_toml(builtin_colors(slug).expect("bundled")).expect("bundled palette parses");
                let (theme, wallpaper) = look(&p, None);
                Builtin { name: format!("{BUILTIN_PREFIX}{slug}"), slug, label, light: p.is_light(), theme, wallpaper }
            })
            .collect()
    })
}

/// The bundled theme behind preset name `omarchy-<slug>`.
pub fn builtin(name: &str) -> Option<&'static Builtin> {
    let slug = name.strip_prefix(BUILTIN_PREFIX)?;
    builtins().iter().find(|b| b.slug == slug)
}

/// `[a-z0-9]+(-[a-z0-9]+)*`, at most [`MAX_SLUG`] characters.
pub fn valid_slug(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= MAX_SLUG
        && s.split('-').all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()))
}

/// The slug a repository name gives: lower-case, `omarchy-` / `-theme` trimmed, other characters
/// turned into dashes (`omarchy-osaka-jade-theme` → `osaka-jade`). `None` if nothing is left.
pub fn slug_from_repo(repo: &str) -> Option<String> {
    let lower = repo.trim().trim_end_matches(".git").to_ascii_lowercase();
    let mut s = lower.as_str();
    for p in ["omarchy-", "omarchy_"] {
        s = s.strip_prefix(p).unwrap_or(s);
    }
    for p in ["-theme", "_theme", "-omarchy"] {
        s = s.strip_suffix(p).unwrap_or(s);
    }
    let mut out = String::new();
    for c in s.chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let out: String = out.trim_end_matches('-').chars().take(MAX_SLUG).collect();
    let out = out.trim_end_matches('-').to_string();
    valid_slug(&out).then_some(out)
}

/// A slug as a display name: `osaka-jade` → `Osaka Jade`.
pub fn label_from_slug(slug: &str) -> String {
    slug.split('-')
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_ascii_uppercase().to_string() + c.as_str()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// `themes/<slug>.toml`: an Omarchy theme imported from a git repository. `theme` and `wallpaper`
/// are what applying it writes (derived from `palette` at import; hand edits are kept);
/// `backgrounds` are its pictures, stored in `wallpapers/` like uploads.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImportedTheme {
    pub label: String,
    /// Where it came from (`https://github.com/<owner>/<repo>`).
    pub source: String,
    #[serde(default)]
    pub backgrounds: Vec<String>,
    #[serde(default)]
    pub palette: Palette,
    #[serde(default)]
    pub theme: ThemeLayer,
    #[serde(default)]
    pub wallpaper: WallpaperLayer,
}

impl ImportedTheme {
    /// A new import: the look from `palette`, the first background (if any) as its wallpaper.
    pub fn new(label: String, source: String, palette: Palette, backgrounds: Vec<String>) -> Self {
        let (theme, wallpaper) = look(&palette, backgrounds.first().map(String::as_str));
        ImportedTheme { label, source, backgrounds, palette, theme, wallpaper }
    }

    /// The file's text, with a header comment.
    pub fn to_toml(&self) -> String {
        // f32 keys (opacity, dim) print as 0.6200000047683716 otherwise: keep 4 decimals.
        fn tidy(v: &mut toml::Value) {
            match v {
                toml::Value::Float(f) => *f = (*f * 10_000.0).round() / 10_000.0,
                toml::Value::Table(t) => t.iter_mut().for_each(|(_, v)| tidy(v)),
                toml::Value::Array(a) => a.iter_mut().for_each(tidy),
                _ => {}
            }
        }
        let mut v = toml::Value::try_from(self).expect("imported theme serialises");
        tidy(&mut v);
        let body = toml::to_string(&v).expect("imported theme serialises");
        format!("# Omarchy theme imported by Tessel from {}\n# Apply it from Customise > Imported, or set `preset = \"imported-<file name>\"` in [theme].\n\n{body}", self.source)
    }
}

/// Load-time checks for `themes/<slug>.toml`.
pub(crate) fn validate_imported(t: &ImportedTheme) -> Result<(), String> {
    if t.theme.preset.is_some() {
        return Err("theme.preset is not allowed in an imported theme".into());
    }
    if t.theme.tile_opacity.is_some_and(|v| !(0.0..=1.0).contains(&v)) {
        return Err("theme.tile_opacity must be between 0 and 1".into());
    }
    crate::wallpaper::validate(&t.wallpaper, "wallpaper")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs() {
        assert_eq!(slug_from_repo("omarchy-osaka-jade-theme").as_deref(), Some("osaka-jade"));
        assert_eq!(slug_from_repo("Omarchy-Sequoia-Light.git").as_deref(), Some("sequoia-light"));
        assert_eq!(slug_from_repo("my_cool.theme").as_deref(), Some("my-cool-theme"));
        assert_eq!(slug_from_repo("---"), None);
        assert!(valid_slug("a-b2") && !valid_slug("a--b") && !valid_slug("-a") && !valid_slug("A"));
        assert_eq!(label_from_slug("osaka-jade"), "Osaka Jade");
    }

    #[test]
    fn every_builtin_parses() {
        assert_eq!(builtins().len(), 24);
        for (slug, _) in BUILTINS {
            assert!(builtin(&format!("omarchy-{slug}")).is_some(), "{slug}");
        }
        assert!(builtin("omarchy-nope").is_none());
        assert!(builtin("tokyo-night").is_none());
    }
}
