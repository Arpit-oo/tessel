//! Wallpaper layers (`[wallpaper]` global, per device, per page) and their resolution.
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WallKind { #[default] None, Color, Gradient, Image, Live, AlbumArt }

/// Built-in live wallpapers: WebGL shaders (aurora, orbs, grain) and still patterns drawn in
/// the wallpaper's first gradient stop over its colour (drip: blobs melting from the top edge;
/// sparkle: faint four-point stars).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LiveKind { #[default] Aurora, Orbs, Grain, Drip, Sparkle }

/// How `kind = "album_art"` draws the cover: Tessel's slow drift, or one of Bountiful Lyrics'
/// backdrops (frosted glass, film grain over album colours, cinematic blur, ambient light).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AlbumLook { #[default] Drift, Frosted, Grain, Cinematic, Ambient }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Orientation { Landscape, Portrait }

/// One `[wallpaper]` table. Every key is optional and only overrides what it sets; the
/// `landscape` / `portrait` sub-tables override the base keys for that orientation.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WallpaperLayer {
    pub kind: Option<WallKind>,
    pub live: Option<LiveKind>,
    /// Album-art look (`kind = "album_art"`).
    pub album_look: Option<AlbumLook>,
    pub color: Option<String>,
    pub gradient: Option<Vec<String>>,
    /// Gradient direction in degrees (CSS `linear-gradient` angle, 0..=360).
    pub angle: Option<u16>,
    /// File name in `%APPDATA%\Tessel\wallpapers\` (`<sha256>.<ext>`).
    pub image: Option<String>,
    /// Darkening over the wallpaper, 0..1.
    pub dim: Option<f32>,
    /// Blur in px.
    pub blur: Option<u32>,
    pub saturation: Option<f32>,
    /// Tilt parallax via device orientation.
    pub parallax: Option<bool>,
    pub landscape: Option<Box<WallpaperLayer>>,
    pub portrait: Option<Box<WallpaperLayer>>,
}

/// Fully resolved wallpaper for one orientation.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Wallpaper {
    pub kind: WallKind,
    pub live: LiveKind,
    pub album_look: AlbumLook,
    pub color: String,
    pub gradient: Vec<String>,
    pub angle: u16,
    pub image: Option<String>,
    pub dim: f32,
    pub blur: u32,
    pub saturation: f32,
    pub parallax: bool,
}

impl Default for Wallpaper {
    /// Today's look: no wallpaper over the app's dark background.
    fn default() -> Self {
        Wallpaper {
            kind: WallKind::None,
            live: LiveKind::Aurora,
            album_look: AlbumLook::Drift,
            color: "#0b0b10".into(),
            gradient: vec![],
            angle: 155,
            image: None,
            dim: 0.35,
            blur: 0,
            saturation: 1.0,
            parallax: false,
        }
    }
}

fn apply(w: &mut Wallpaper, l: &WallpaperLayer) {
    if let Some(v) = l.kind { w.kind = v; }
    if let Some(v) = l.live { w.live = v; }
    if let Some(v) = l.album_look { w.album_look = v; }
    if let Some(v) = &l.color { w.color = v.clone(); }
    if let Some(v) = &l.gradient { w.gradient = v.clone(); }
    if let Some(v) = l.angle { w.angle = v; }
    if let Some(v) = &l.image { w.image = Some(v.clone()); }
    if let Some(v) = l.dim { w.dim = v; }
    if let Some(v) = l.blur { w.blur = v; }
    if let Some(v) = l.saturation { w.saturation = v; }
    if let Some(v) = l.parallax { w.parallax = v; }
}

/// `layers` go from least to most specific; each applies its base keys, then its `o` sub-table.
pub fn resolve_wallpaper(layers: &[&WallpaperLayer], o: Orientation) -> Wallpaper {
    let mut w = Wallpaper::default();
    for l in layers {
        apply(&mut w, l);
        let sub = match o {
            Orientation::Landscape => &l.landscape,
            Orientation::Portrait => &l.portrait,
        };
        if let Some(s) = sub {
            apply(&mut w, s);
        }
    }
    w
}

/// Load-time checks for one wallpaper table (`at` names it in messages).
pub(crate) fn validate(l: &WallpaperLayer, at: &str) -> Result<(), String> {
    let check = |l: &WallpaperLayer, at: &str| -> Result<(), String> {
        if l.dim.is_some_and(|v| !(0.0..=1.0).contains(&v)) {
            return Err(format!("{at}.dim must be between 0 and 1"));
        }
        if l.saturation.is_some_and(|v| !(0.0..=4.0).contains(&v)) {
            return Err(format!("{at}.saturation must be between 0 and 4"));
        }
        if l.angle.is_some_and(|v| v > 360) {
            return Err(format!("{at}.angle must be between 0 and 360"));
        }
        Ok(())
    };
    check(l, at)?;
    for (name, sub) in [("landscape", &l.landscape), ("portrait", &l.portrait)] {
        if let Some(s) = sub {
            let at = format!("{at}.{name}");
            if s.landscape.is_some() || s.portrait.is_some() {
                return Err(format!("{at} cannot have its own landscape/portrait tables"));
            }
            check(s, &at)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn later_layers_override_only_their_keys() {
        let a = WallpaperLayer { kind: Some(WallKind::Live), dim: Some(0.5), ..Default::default() };
        let b = WallpaperLayer { kind: Some(WallKind::Color), ..Default::default() };
        let w = resolve_wallpaper(&[&a, &b], Orientation::Landscape);
        assert_eq!((w.kind, w.dim), (WallKind::Color, 0.5));
    }

    #[test]
    fn sub_table_of_less_specific_layer_loses_to_more_specific_base() {
        let global: WallpaperLayer = toml::from_str("[portrait]\nkind = \"image\"\nimage = \"x.png\"").unwrap();
        let device: WallpaperLayer = toml::from_str("kind = \"live\"").unwrap();
        let w = resolve_wallpaper(&[&global, &device], Orientation::Portrait);
        assert_eq!((w.kind, w.image.as_deref()), (WallKind::Live, Some("x.png")));
    }

    #[test]
    fn nested_orientation_and_ranges_rejected() {
        let l: WallpaperLayer = toml::from_str("[portrait.landscape]\nkind = \"none\"").unwrap();
        assert!(validate(&l, "wallpaper").unwrap_err().contains("wallpaper.portrait"));
        let l: WallpaperLayer = toml::from_str("dim = 1.5").unwrap();
        assert!(validate(&l, "wallpaper").unwrap_err().contains("dim"));
        let l: WallpaperLayer = toml::from_str("saturation = 2.0").unwrap();
        validate(&l, "wallpaper").unwrap();
        let l: WallpaperLayer = toml::from_str("angle = 400").unwrap();
        assert!(validate(&l, "wallpaper").unwrap_err().contains("angle"));
    }

    #[test]
    fn album_look_defaults_to_drift_and_rejects_unknown() {
        assert_eq!(resolve_wallpaper(&[], Orientation::Landscape).album_look, AlbumLook::Drift);
        let l: WallpaperLayer = toml::from_str("kind = \"album_art\"
album_look = \"frosted\"").unwrap();
        assert_eq!(resolve_wallpaper(&[&l], Orientation::Portrait).album_look, AlbumLook::Frosted);
        for v in ["grain", "cinematic", "ambient", "drift"] {
            toml::from_str::<WallpaperLayer>(&format!("album_look = \"{v}\"")).unwrap();
        }
        assert!(toml::from_str::<WallpaperLayer>("album_look = \"sky\"").is_err());
    }

    #[test]
    fn gradient_angle_defaults_to_todays_and_overrides() {
        assert_eq!(resolve_wallpaper(&[], Orientation::Landscape).angle, 155);
        let l: WallpaperLayer = toml::from_str("kind = \"gradient\"\nangle = 90").unwrap();
        assert_eq!(resolve_wallpaper(&[&l], Orientation::Portrait).angle, 90);
    }
}
