use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn d_accent() -> String { "#7c5cff".into() }
fn d_radius() -> u32 { 18 }
fn d_gap() -> u32 { 10 }
fn d_font() -> String { "Plus Jakarta Sans".into() }
fn d_idle() -> u32 { 5 }
fn d_span() -> [u8; 2] { [1, 1] }
fn d_true() -> bool { true }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[serde(default)]
pub struct Theme {
    pub accent: String,
    pub radius: u32,
    pub gap: u32,
    pub font: String,
    pub idle_minutes: u32,
}
impl Default for Theme {
    fn default() -> Self {
        Theme { accent: d_accent(), radius: d_radius(), gap: d_gap(), font: d_font(), idle_minutes: d_idle() }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeviceCfg {
    #[serde(default)]
    pub start_profile: String,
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
    pub theme: Theme,
    pub devices: BTreeMap<String, DeviceCfg>,
    pub context: Vec<ContextRule>,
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

#[derive(Debug, Clone, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub action: Action,
    #[serde(default)]
    pub delay_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Deserialize, JsonSchema)]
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
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TileStyle {
    pub bg: Option<String>,
    pub fg: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Triggers {
    pub tap: Option<Action>,
    pub long: Option<Action>,
    pub double: Option<Action>,
    pub hold: Option<Action>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum VisStyle { #[default] Bars, Mirror, Radial }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Metric { Cpu, Ram, Gpu, GpuTemp, Net }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum WidgetKind {
    NowPlaying,
    FlipClock {
        #[serde(default)]
        seconds: bool,
        #[serde(default = "d_true")]
        h24: bool,
    },
    Visualizer {
        #[serde(default)]
        style: VisStyle,
    },
    Volume,
    Gauge { metric: Metric },
    Timer { minutes: u32 },
}

/// Accepts `widget = "now_playing"` or `widget = { kind = "...", ... }`.
/// Goes through `toml::Value` (not an untagged enum) so errors name the real cause.
fn de_widget<'de, D: Deserializer<'de>>(d: D) -> Result<Option<WidgetKind>, D::Error> {
    use serde::de::Error;
    match toml::Value::deserialize(d)? {
        toml::Value::String(n) => match n.as_str() {
            "now_playing" => Ok(Some(WidgetKind::NowPlaying)),
            "flip_clock" => Ok(Some(WidgetKind::FlipClock { seconds: false, h24: true })),
            "visualizer" => Ok(Some(WidgetKind::Visualizer { style: VisStyle::Bars })),
            "volume" => Ok(Some(WidgetKind::Volume)),
            "gauge" | "timer" => Err(D::Error::custom(format!(
                "widget \"{n}\" needs parameters; use widget = {{ kind = \"{n}\", ... }}"
            ))),
            other => Err(D::Error::custom(format!("unknown widget kind \"{other}\""))),
        },
        v @ toml::Value::Table(_) => WidgetKind::deserialize(v).map(Some).map_err(D::Error::custom),
        _ => Err(D::Error::custom("widget must be a string or a table with `kind`")),
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Folder {
    pub id: String,
    pub grid: Grid,
    #[serde(default, rename = "tile")]
    pub tiles: Vec<Tile>,
}

#[derive(Debug, Clone, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Tile {
    pub pos: [u8; 2],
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
    pub grid: Grid,
    #[serde(default, rename = "tile")]
    pub tiles: Vec<Tile>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Config {
    pub global: GlobalConfig,
    pub profiles: BTreeMap<String, Profile>,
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

/// Load `tessel.toml` (optional) and `profiles/*.toml` from `dir`. Profile key = file stem.
pub fn load_dir(dir: &Path) -> Result<Config, ConfigError> {
    let gfile = dir.join("tessel.toml");
    let global = if gfile.exists() { parse(&gfile, &read(&gfile)?)? } else { GlobalConfig::default() };
    let mut profiles = BTreeMap::new();
    let pdir = dir.join("profiles");
    if pdir.is_dir() {
        let rd = std::fs::read_dir(&pdir).map_err(|e| ConfigError {
            file: pdir.clone(), line: None, msg: e.to_string(),
        })?;
        let mut files: Vec<PathBuf> = rd
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "toml"))
            .collect();
        files.sort();
        for f in files {
            let p: Profile = parse(&f, &read(&f)?)?;
            crate::validate::validate_profile(&p).map_err(|msg| ConfigError {
                file: f.clone(), line: None, msg,
            })?;
            let stem = f.file_stem().unwrap().to_string_lossy().into_owned();
            profiles.insert(stem, p);
        }
    }
    let cfg = Config { global, profiles };
    crate::validate::validate_config(&cfg).map_err(|msg| ConfigError { file: gfile, line: None, msg })?;
    Ok(cfg)
}

/// JSON Schema for a profile file (the root type users hand-edit).
pub fn json_schema() -> String {
    serde_json::to_string_pretty(&schemars::schema_for!(Profile)).unwrap()
}
