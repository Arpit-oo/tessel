//! How the lyrics screen and lyrics cards look on a device: `[devices.<name>.lyrics]` in
//! `tessel.toml`. The ids are Bountiful Lyrics' own (`vendor/bountiful-lyrics/packages/core/src/
//! settings.ts` `STYLE_IDS`, `FONT_IDS`, `BACKGROUND_IDS`, `GLOW_ANIMATIONS`), so the client hands
//! them to its `Stage` unchanged.
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Lyric style. Fisheye and Chat ("Texting") are the featured ones.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LyricStyle {
    #[default]
    Fisheye,
    Chat,
    Constellation,
    Garden,
    Codestyle,
    Brat,
    Zine,
    Riso,
    Riot,
    Typewriter,
    Karaoke,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LyricFont {
    #[default]
    Jakarta,
    Dm,
    Serif,
    Bagel,
    Shrikhand,
    Marker,
    Anton,
    Fredoka,
    Gluten,
    Samarkan,
    Electro,
    Bethellen,
    Chatfavour,
    Didoska,
    Bangers,
    Mono,
}

/// What sits behind the lyrics. `auto` gives each style the backdrop it was designed against;
/// `art` is the frosted album art.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LyricBackground {
    #[default]
    Auto,
    Gradient,
    Cinematic,
    Ambient,
    Art,
    Raw,
    Grain,
    Sky,
    Black,
}

/// Edge glow in the album's colours: its animation, or `none` for no glow.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LyricGlow {
    #[default]
    Music,
    Orbit,
    Default,
    Idle,
    None,
}

/// `[devices.<name>.lyrics]`: every key optional.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LyricsLayer {
    pub style: Option<LyricStyle>,
    pub font: Option<LyricFont>,
    pub background: Option<LyricBackground>,
    pub glow: Option<LyricGlow>,
}

/// The resolved look a device gets in its snapshot.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct LyricsLook {
    pub style: LyricStyle,
    pub font: LyricFont,
    pub background: LyricBackground,
    pub glow: LyricGlow,
}

/// Defaults (Fisheye, Plus Jakarta Sans, auto backdrop, music glow) with `layer` over them.
pub fn resolve_lyrics(layer: Option<&LyricsLayer>) -> LyricsLook {
    let d = LyricsLook::default();
    let Some(l) = layer else { return d };
    LyricsLook {
        style: l.style.unwrap_or(d.style),
        font: l.font.unwrap_or(d.font),
        background: l.background.unwrap_or(d.background),
        glow: l.glow.unwrap_or(d.glow),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_fisheye_jakarta_auto_music() {
        let l = resolve_lyrics(None);
        assert_eq!(
            serde_json::to_value(l).unwrap(),
            serde_json::json!({"style":"fisheye","font":"jakarta","background":"auto","glow":"music"})
        );
    }

    #[test]
    fn layer_overrides_only_its_keys() {
        let layer: LyricsLayer = toml::from_str("style = \"chat\"\nglow = \"none\"").unwrap();
        let l = resolve_lyrics(Some(&layer));
        assert_eq!((l.style, l.font, l.background, l.glow), (LyricStyle::Chat, LyricFont::Jakarta, LyricBackground::Auto, LyricGlow::None));
    }

    #[test]
    fn unknown_keys_and_values_are_errors() {
        assert!(toml::from_str::<LyricsLayer>("colour = \"red\"").is_err());
        assert!(toml::from_str::<LyricsLayer>("style = \"texting\"").is_err());
        assert!(toml::from_str::<LyricsLayer>("font = \"geist\"").is_err());
        assert!(toml::from_str::<LyricsLayer>("background = \"frosted\"").is_err());
    }

    #[test]
    fn every_bountiful_id_parses() {
        for s in ["constellation", "garden", "fisheye", "codestyle", "chat", "brat", "zine", "riso", "riot", "typewriter", "karaoke"] {
            toml::from_str::<LyricsLayer>(&format!("style = \"{s}\"")).unwrap();
        }
        for f in ["jakarta", "dm", "serif", "bagel", "shrikhand", "marker", "anton", "fredoka", "gluten", "samarkan", "electro", "bethellen", "chatfavour", "didoska", "bangers", "mono"] {
            toml::from_str::<LyricsLayer>(&format!("font = \"{f}\"")).unwrap();
        }
        for b in ["auto", "gradient", "cinematic", "ambient", "art", "raw", "grain", "sky", "black"] {
            toml::from_str::<LyricsLayer>(&format!("background = \"{b}\"")).unwrap();
        }
        for g in ["music", "orbit", "default", "idle", "none"] {
            toml::from_str::<LyricsLayer>(&format!("glow = \"{g}\"")).unwrap();
        }
    }
}
