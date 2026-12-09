use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub use crate::theme::{AccentFrom, Theme, ThemeLayer, TileStyleKind};
pub use crate::wallpaper::{LiveKind, Orientation, WallKind, Wallpaper, WallpaperLayer};

fn d_span() -> [u8; 2] { [1, 1] }
fn d_true() -> bool { true }

/// `[devices.<name>]` in `tessel.toml`, keyed by the device name from pairing
/// (`default` = fallback start profile for devices without their own).
#[derive(Debug, Clone, Default, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeviceCfg {
    pub start_profile: Option<String>,
    /// Partial theme override for this device (applied over the global `[theme]`).
    pub theme: Option<ThemeLayer>,
    /// Wallpaper override for this device (over the global `[wallpaper]`).
    pub wallpaper: Option<WallpaperLayer>,
    /// Lyrics screen and lyrics card look on this device (style, font, background, glow).
    pub lyrics: Option<crate::lyrics::LyricsLayer>,
}

#[derive(Debug, Clone, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ContextRule {
    pub app: String,
    pub profile: String,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[serde(default)]
pub struct GlobalConfig {
    pub theme: ThemeLayer,
    pub wallpaper: Option<WallpaperLayer>,
    pub devices: BTreeMap<String, DeviceCfg>,
    pub context: Vec<ContextRule>,
    pub lyrics: LyricsCfg,
}

/// `[lyrics]` in `tessel.toml`. With `enabled = false` the host sends nothing to lrclib.net.
#[derive(Debug, Clone, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[serde(default)]
pub struct LyricsCfg {
    pub enabled: bool,
}

impl Default for LyricsCfg {
    fn default() -> Self {
        Self { enabled: true }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Grid {
    pub cols: u8,
    pub rows: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MediaCmd { PlayPause, Next, Prev, VolUp, VolDown, Mute }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PowerCmd { Lock, Sleep, Restart, Shutdown }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub action: Action,
    #[serde(default)]
    pub delay_ms: u64,
}

/// Serialises in the TOML shape (`{ hotkey = "ctrl+b" }`, `"back"`), so the editor can show and
/// send it back unchanged.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Hotkey(String),
    Text(String),
    Launch {
        path: String,
        #[serde(default)]
        args: Vec<String>,
    },
    Url(String),
    Media(MediaCmd),
    Power(PowerCmd),
    Multi(Vec<Step>),
    Folder(String),
    Back,
    Profile(String),
    OpenScreen(String),
    Timer { minutes: u32 },
    /// Bring an app's window to the front (`{ focus = { app = "Code.exe", path = "C:/.../Code.exe" } }`),
    /// matched by its process image name. If it isn't running, `path` (when given) is opened and
    /// the action fails, so a `multi` never sends its keys into whatever else is in front.
    Focus {
        app: String,
        #[serde(default)]
        path: Option<String>,
    },
    /// Close the app in front on the PC (`"kill_active"`): ends the foreground window's
    /// process. Refuses protected Windows processes, Tessel itself and the desktop shell.
    KillActive,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TileStyle {
    pub bg: Option<String>,
    pub fg: Option<String>,
    /// Card background picture: file name in `%APPDATA%\Tessel\wallpapers\`.
    pub image: Option<String>,
    /// Glass card (backdrop blur) on/off for this card, overriding the theme's tile style.
    pub glass: Option<bool>,
    /// Per-card accent for glow/ring.
    pub accent: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Triggers {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tap: Option<Action>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub long: Option<Action>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub double: Option<Action>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hold: Option<Action>,
}

/// How a visualizer card draws the spectrum.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum VisStyle {
    /// Bars on a floor, with falling peak caps (see `caps`).
    #[default]
    Bars,
    /// Bars growing both ways from the centre line.
    Mirror,
    /// Spokes around the album art.
    Radial,
    /// Glowing oscilloscope-like curves, mirrored about the centre.
    Wave,
    /// Circular spectrum: bars both ways from a bass-pulsed, slowly turning ring.
    Ring,
    /// Dot-matrix LED columns with a falling peak dot, like the dot clock.
    Led,
    /// Stacked ridgelines of recent frames ("Unknown Pleasures").
    Peaks,
    /// A soft blob whose size and wobble follow bass, mids and treble.
    Orb,
    /// Particle bursts on the beat.
    Particles,
    /// Synthwave perspective terrain scrolling towards a glowing horizon.
    Terrain,
}

/// Where a visualizer card takes its colours.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum VisColor {
    /// The theme accent (or the card's own accent / album tint).
    #[default]
    Accent,
    /// A hue sweep across the bands.
    Rainbow,
    /// The playing album art's palette (falls back to the accent).
    Palette,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Metric { Cpu, Ram, Gpu, GpuTemp, Net }

/// How a clock card draws the time.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ClockStyle {
    /// LED dot grid (5×7 glyphs).
    #[default]
    DotMatrix,
    /// Split-flap cards.
    Flip,
}

/// What a timer card counts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TimerMode {
    /// Down from `minutes` to zero, then buzz.
    #[default]
    Countdown,
    /// Up from zero until paused.
    Stopwatch,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum WidgetKind {
    NowPlaying,
    /// `kind = "clock"`; the old `kind = "flip_clock"` loads as `style = "flip"`.
    Clock {
        #[serde(default)]
        style: ClockStyle,
        #[serde(default)]
        seconds: bool,
        #[serde(default = "d_true")]
        h24: bool,
        /// Weekday and date under the time.
        #[serde(default)]
        date: bool,
    },
    Visualizer {
        #[serde(default)]
        style: VisStyle,
        #[serde(default)]
        color: VisColor,
        /// Falling peak-hold caps (bars style).
        #[serde(default = "d_true")]
        caps: bool,
    },
    Volume,
    Gauge { metric: Metric },
    Timer {
        /// Countdown length (ignored by a stopwatch).
        #[serde(default = "d_timer_minutes")]
        minutes: u32,
        #[serde(default)]
        mode: TimerMode,
    },
    /// Synced lyrics of what's playing, drawn by Bountiful Lyrics in the device's lyrics look.
    Lyrics {},
    /// "Your life in weeks": one dot per week of a `years`-long life from `birth` (YYYY-MM-DD),
    /// lived weeks filled, this week pulsing. Drawn on the device from its own clock.
    LifeWeeks {
        birth: String,
        #[serde(default = "d_life_years")]
        years: u32,
    },
}

fn d_life_years() -> u32 { 90 }

/// Whether `s` is a real calendar date written `YYYY-MM-DD`.
pub fn valid_birth(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let num = |r: std::ops::Range<usize>| s.get(r).filter(|t| t.bytes().all(|c| c.is_ascii_digit())).and_then(|t| t.parse::<u32>().ok());
    let (Some(y), Some(m), Some(d)) = (num(0..4), num(5..7), num(8..10)) else { return false };
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let days = match m { 1 | 3 | 5 | 7 | 8 | 10 | 12 => 31, 4 | 6 | 9 | 11 => 30, 2 if leap => 29, 2 => 28, _ => return false };
    (1900..=2100).contains(&y) && (1..=days).contains(&d)
}

fn d_timer_minutes() -> u32 { 25 }

/// Name the clock widget had before it got styles; loads as a flip-style clock.
const FLIP_CLOCK: &str = "flip_clock";

/// Accepts `widget = "now_playing"` or `widget = { kind = "...", ... }`.
/// Goes through `toml::Value` (not an untagged enum) so errors name the real cause.
fn de_widget<'de, D: Deserializer<'de>>(d: D) -> Result<Option<WidgetKind>, D::Error> {
    use serde::de::Error;
    match toml::Value::deserialize(d)? {
        toml::Value::String(n) => match n.as_str() {
            "now_playing" => Ok(Some(WidgetKind::NowPlaying)),
            "clock" | FLIP_CLOCK => Ok(Some(WidgetKind::Clock {
                style: if n == FLIP_CLOCK { ClockStyle::Flip } else { ClockStyle::DotMatrix },
                seconds: false,
                h24: true,
                date: false,
            })),
            "visualizer" => Ok(Some(WidgetKind::Visualizer { style: VisStyle::Bars, color: VisColor::Accent, caps: true })),
            "volume" => Ok(Some(WidgetKind::Volume)),
            "lyrics" => Ok(Some(WidgetKind::Lyrics {})),
            "timer" => Ok(Some(WidgetKind::Timer { minutes: d_timer_minutes(), mode: TimerMode::Countdown })),
            "gauge" => Err(D::Error::custom(format!(
                "widget \"{n}\" needs parameters; use widget = {{ kind = \"{n}\", ... }}"
            ))),
            other => Err(D::Error::custom(format!("unknown widget kind \"{other}\""))),
        },
        toml::Value::Table(mut t) => {
            if t.get("kind").and_then(toml::Value::as_str) == Some(FLIP_CLOCK) {
                t.insert("kind".into(), "clock".into());
                t.entry("style").or_insert_with(|| "flip".into());
            }
            WidgetKind::deserialize(toml::Value::Table(t)).map(Some).map_err(D::Error::custom)
        }
        _ => Err(D::Error::custom("widget must be a string or a table with `kind`")),
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Folder {
    pub id: String,
    pub grid: Grid,
    /// Portrait layout of this folder; absent = the landscape grid transposed.
    pub portrait: Option<Portrait>,
    #[serde(default, rename = "tile")]
    pub tiles: Vec<Tile>,
}

/// `[portrait]`: where tiles sit in portrait. Tiles are defined once (in `[[tile]]`); this
/// only places them, by `id`. Tiles without a placement are "not placed" in portrait.
#[derive(Debug, Clone, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Portrait {
    pub grid: Grid,
    #[serde(default)]
    pub place: Vec<Placement>,
}

#[derive(Debug, Clone, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Placement {
    /// The `id` of a tile on the same level.
    pub id: String,
    pub pos: [u8; 2],
    #[serde(default = "d_span")]
    pub span: [u8; 2],
}

#[derive(Debug, Clone, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Tile {
    /// Stable id, unique within the profile (incl. folders). Needed for portrait placement.
    pub id: Option<String>,
    /// Landscape position; absent = not placed in landscape.
    pub pos: Option<[u8; 2]>,
    #[serde(default = "d_span")]
    pub span: [u8; 2],
    pub label: Option<String>,
    pub icon: Option<String>,
    pub style: Option<TileStyle>,
    #[serde(default)]
    pub on: Triggers,
    #[serde(default, deserialize_with = "de_widget")]
    pub widget: Option<WidgetKind>,
    pub folder: Option<Folder>,
}

#[derive(Debug, Clone, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub name: String,
    /// Landscape grid.
    pub grid: Grid,
    /// Portrait layout; absent = the landscape grid transposed.
    pub portrait: Option<Portrait>,
    /// Page wallpaper (most specific layer).
    pub wallpaper: Option<WallpaperLayer>,
    #[serde(default, rename = "tile")]
    pub tiles: Vec<Tile>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Config {
    pub global: GlobalConfig,
    /// Shared pages: `profiles/<key>.toml`.
    pub profiles: BTreeMap<String, Profile>,
    /// Device-only pages by device name: `devices/<name>/profiles/<key>.toml`.
    pub device_profiles: BTreeMap<String, BTreeMap<String, Profile>>,
    /// Imported Omarchy themes by preset name (`imported-<slug>`): `themes/<slug>.toml`.
    pub themes: BTreeMap<String, crate::omarchy::ImportedTheme>,
}

impl Config {
    /// A preset's full theme: built-in, bundled Omarchy, or imported into this config.
    pub fn preset_theme(&self, name: &str) -> Option<ThemeLayer> {
        crate::theme::preset(name).or_else(|| self.themes.get(name).map(|t| t.theme.clone()))
    }

    /// A preset's default wallpaper: built-in, bundled Omarchy, or imported into this config.
    pub fn preset_wallpaper(&self, name: &str) -> Option<WallpaperLayer> {
        crate::theme::preset_wallpaper(name).or_else(|| self.themes.get(name).map(|t| t.wallpaper.clone()))
    }

    /// Whether `[theme]` or any `[devices.*.theme]` uses preset `name`.
    pub fn preset_in_use(&self, name: &str) -> bool {
        let uses = |t: &ThemeLayer| t.preset.as_deref() == Some(name);
        uses(&self.global.theme) || self.global.devices.values().any(|d| d.theme.as_ref().is_some_and(uses))
    }
}

/// Imported themes: every `*.toml` in `tdir`, keyed `imported-<file stem>`.
fn load_themes(tdir: &Path) -> Result<BTreeMap<String, crate::omarchy::ImportedTheme>, ConfigError> {
    let mut out = BTreeMap::new();
    if !tdir.is_dir() {
        return Ok(out);
    }
    for f in list_dir(tdir)?.into_iter().filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "toml")) {
        let stem = f.file_stem().unwrap().to_string_lossy().into_owned();
        let err = |msg: String| ConfigError { file: f.clone(), line: None, msg };
        if !crate::omarchy::valid_slug(&stem) {
            return Err(err("theme file names must be lower-case letters, digits and single dashes".into()));
        }
        let t: crate::omarchy::ImportedTheme = parse(&f, &read(&f)?)?;
        crate::omarchy::validate_imported(&t).map_err(err)?;
        out.insert(format!("{}{stem}", crate::omarchy::IMPORTED_PREFIX), t);
    }
    Ok(out)
}

/// Where a page comes from for a device.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Scope { #[default] Shared, Device }

/// The page `key` as `device` sees it: its device-only copy if there is one, else the shared one.
pub fn profile_for<'a>(cfg: &'a Config, device: &str, key: &str) -> Option<(&'a Profile, Scope)> {
    if let Some(p) = cfg.device_profiles.get(device).and_then(|m| m.get(key)) {
        return Some((p, Scope::Device));
    }
    cfg.profiles.get(key).map(|p| (p, Scope::Shared))
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConfigError {
    pub file: PathBuf,
    pub line: Option<usize>,
    pub msg: String,
}
impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.line {
            Some(l) => write!(f, "{}:{}: {}", self.file.display(), l, self.msg),
            None => write!(f, "{}: {}", self.file.display(), self.msg),
        }
    }
}
impl std::error::Error for ConfigError {}

fn parse<T: serde::de::DeserializeOwned>(file: &Path, text: &str) -> Result<T, ConfigError> {
    toml::from_str(text).map_err(|e| ConfigError {
        file: file.to_path_buf(),
        line: e.span().map(|s| text[..s.start.min(text.len())].matches('\n').count() + 1),
        msg: e.message().to_string(),
    })
}

fn read(file: &Path) -> Result<String, ConfigError> {
    std::fs::read_to_string(file).map_err(|e| ConfigError {
        file: file.to_path_buf(),
        line: None,
        msg: e.to_string(),
    })
}

fn list_dir(dir: &Path) -> Result<Vec<PathBuf>, ConfigError> {
    let rd = std::fs::read_dir(dir).map_err(|e| ConfigError {
        file: dir.to_path_buf(), line: None, msg: e.to_string(),
    })?;
    let mut paths: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
    paths.sort();
    Ok(paths)
}

/// Every `*.toml` in `pdir` (if it exists), parsed and validated, keyed by file stem.
fn load_profiles(pdir: &Path) -> Result<BTreeMap<String, Profile>, ConfigError> {
    let mut profiles = BTreeMap::new();
    if !pdir.is_dir() {
        return Ok(profiles);
    }
    for f in list_dir(pdir)?.into_iter().filter(|p| p.extension().is_some_and(|x| x == "toml")) {
        let p: Profile = parse(&f, &read(&f)?)?;
        crate::validate::validate_profile(&p).map_err(|msg| ConfigError {
            file: f.clone(), line: None, msg,
        })?;
        let stem = f.file_stem().unwrap().to_string_lossy().into_owned();
        profiles.insert(stem, p);
    }
    Ok(profiles)
}

/// Folder name under `devices/` for the device called `name`. Windows-safe and reversible
/// ([`device_name_from_dir`]): `< > : " / \ | ? * %`, control characters and a trailing dot or
/// space are percent-encoded (`%XX` per UTF-8 byte); everything else is kept as is.
pub fn device_dir_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut chars = name.chars().peekable();
    while let Some(c) = chars.next() {
        let last = chars.peek().is_none();
        let encode = matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' | '%')
            || c.is_control()
            || (last && matches!(c, '.' | ' '));
        if encode {
            for b in c.to_string().bytes() {
                out.push_str(&format!("%{b:02X}"));
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// The device name a `devices/` folder stands for: decodes `%XX`; malformed escapes are kept.
pub fn device_name_from_dir(dir: &str) -> String {
    let b = dir.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |c: u8| (c as char).to_digit(16);
        if b[i] == b'%' && i + 2 < b.len() {
            if let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2])) {
                out.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Load `tessel.toml` (optional), `profiles/*.toml` and `devices/<folder>/profiles/*.toml` from
/// `dir`. Profile key = file stem; device name = folder name decoded by [`device_name_from_dir`].
pub fn load_dir(dir: &Path) -> Result<Config, ConfigError> {
    let gfile = dir.join("tessel.toml");
    let global = if gfile.exists() { parse(&gfile, &read(&gfile)?)? } else { GlobalConfig::default() };
    let profiles = load_profiles(&dir.join("profiles"))?;
    let mut device_profiles = BTreeMap::new();
    let ddir = dir.join("devices");
    if ddir.is_dir() {
        for d in list_dir(&ddir)?.into_iter().filter(|p| p.is_dir()) {
            let pages = load_profiles(&d.join("profiles"))?;
            if !pages.is_empty() {
                device_profiles.insert(device_name_from_dir(&d.file_name().unwrap().to_string_lossy()), pages);
            }
        }
    }
    let themes = load_themes(&dir.join("themes"))?;
    let cfg = Config { global, profiles, device_profiles, themes };
    crate::validate::validate_config(&cfg).map_err(|msg| ConfigError { file: gfile, line: None, msg })?;
    Ok(cfg)
}

/// JSON Schema for a profile file (the root type users hand-edit).
pub fn json_schema() -> String {
    serde_json::to_string_pretty(&schemars::schema_for!(Profile)).unwrap()
}

/// JSON Schema for `tessel.toml` (theme presets, wallpaper, devices, context rules).
pub fn global_json_schema() -> String {
    serde_json::to_string_pretty(&schemars::schema_for!(GlobalConfig)).unwrap()
}
