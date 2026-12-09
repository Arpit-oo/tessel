use crate::config::{profile_for, Config, Grid, Scope, Tile, TileStyle, Triggers, WidgetKind};
use crate::layout::{level, portrait_slots, tile_key_at, Level};
use crate::nav::{NavState, Screen};
use crate::theme::{resolve_theme_with, Theme};
use crate::wallpaper::{resolve_wallpaper, Orientation, Wallpaper, WallpaperLayer};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Banner {
    pub level: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Has {
    pub tap: bool,
    pub long: bool,
    pub double: bool,
    pub hold: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TileView {
    /// Snapshot/press id (see [`crate::layout::tile_key`]).
    pub id: String,
    /// Position and span in this layout (`[0,0]` for tiles in a "not placed" tray).
    pub pos: [u8; 2],
    pub span: [u8; 2],
    /// The tile's TOML `id`, if it has one.
    pub key: Option<String>,
    pub label: Option<String>,
    pub icon: Option<String>,
    pub style: Option<TileStyle>,
    pub widget: Option<WidgetKind>,
    pub has: Has,
    /// The tile's actions in their TOML shape, for the card editor.
    pub on: Triggers,
    /// The tile opens a folder (`[tile.folder]`).
    pub folder: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LevelLayout {
    pub grid: Grid,
    pub tiles: Vec<TileView>,
}

/// Tiles of the current level with no place in each orientation (the editor's tray).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Unplaced {
    pub landscape: Vec<TileView>,
    pub portrait: Vec<TileView>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WallpaperSet {
    pub landscape: Wallpaper,
    pub portrait: Wallpaper,
}

/// Wallpaper keys a layer sets, per orientation (its base keys plus that orientation's sub-table).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct OrientKeys {
    pub landscape: Vec<String>,
    pub portrait: Vec<String>,
}

/// Keys more specific layers set for this device, so the Customise sheet can tell that an "All
/// devices" change won't show here ("This device overrides this").
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Overrides {
    /// Theme keys the device layer sets (all of them when it has a preset).
    pub theme: Vec<String>,
    /// Wallpaper keys the device layer sets, its preset's default wallpaper included.
    pub device_wallpaper: OrientKeys,
    /// Wallpaper keys this page sets.
    pub page_wallpaper: OrientKeys,
}

const THEME_KEYS: [&str; 13] = [
    "accent", "accent_from", "text", "muted", "radius", "gap", "font", "tile_style", "tile_opacity", "blur",
    "labels", "icon_scale", "idle_minutes",
];

/// The non-null keys of a serialised layer, without `preset` and the orientation sub-tables.
fn set_keys<T: Serialize>(layer: &T) -> Vec<String> {
    match serde_json::to_value(layer) {
        Ok(serde_json::Value::Object(m)) => m
            .into_iter()
            .filter(|(k, v)| !v.is_null() && !matches!(k.as_str(), "preset" | "landscape" | "portrait"))
            .map(|(k, _)| k)
            .collect(),
        _ => vec![],
    }
}

fn orient_keys(layers: &[&WallpaperLayer]) -> OrientKeys {
    let mut out = OrientKeys::default();
    for (o, keys) in [(Orientation::Landscape, &mut out.landscape), (Orientation::Portrait, &mut out.portrait)] {
        for l in layers {
            let sub = match o {
                Orientation::Landscape => l.landscape.as_deref(),
                Orientation::Portrait => l.portrait.as_deref(),
            };
            for k in set_keys(*l).into_iter().chain(sub.map(set_keys).unwrap_or_default()) {
                if !keys.contains(&k) {
                    keys.push(k);
                }
            }
        }
        keys.sort();
    }
    out
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PageInfo {
    pub key: String,
    pub name: String,
    pub scope: Scope,
    /// A shared page with this key exists (for a device copy: it can go back to shared).
    pub shared: bool,
}

/// A device's screen in CSS pixels (as it last reported it) and its pixel ratio.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Viewport {
    pub w: u32,
    pub h: u32,
    pub dpr: f32,
}

/// A paired device as the PC editor's device picker lists it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DeviceView {
    pub name: String,
    /// Its last reported screen; `None` until it has connected once since this was added.
    pub viewport: Option<Viewport>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Snapshot {
    /// Resolved for this device.
    pub theme: Theme,
    /// Landscape layout of the placed tiles.
    pub grid: Grid,
    pub tiles: Vec<TileView>,
    /// Portrait layout, when the level has a `[portrait]` table (else: transpose landscape).
    pub portrait: Option<LevelLayout>,
    pub unplaced: Unplaced,
    pub wallpaper: WallpaperSet,
    /// Profile key (file stem).
    pub profile: String,
    /// Profile display name.
    pub profile_name: String,
    /// Whether this device sees the shared page or its device-only copy.
    pub scope: Scope,
    /// Every page this device can open, by key.
    pub pages: Vec<PageInfo>,
    /// Config revision (bumped by the host on every reload).
    pub rev: u64,
    pub device_name: String,
    /// Folder ids from the profile root to the current level.
    pub path: Vec<String>,
    pub locked: bool,
    pub screen: Screen,
    pub banners: Vec<Banner>,
    pub agents_badge: u32,
    /// This device has an edit it could undo. Set by the host (it keeps the history); `false` here.
    pub can_undo: bool,
    /// Wall clock at build time; ignored by `==` so it never forces a re-broadcast.
    pub server_time_ms: u64,
    pub overrides: Overrides,
    /// This device's lyrics look (`[devices.<name>.lyrics]` over the defaults).
    pub lyrics: crate::lyrics::LyricsLook,
    /// Paired devices, for the PC editor only (set by the host; absent for devices).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub devices: Option<Vec<DeviceView>>,
    /// Imported Omarchy themes (Customise > Imported), by preset name.
    pub themes: Vec<ImportedView>,
}

/// An imported theme as the Customise sheet shows it: its full look, for the thumbnail and the
/// instant preview while a tap is saving.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ImportedView {
    /// Preset name (`imported-<slug>`).
    pub name: String,
    pub label: String,
    pub source: String,
    pub light: bool,
    pub theme: Theme,
    /// Its default wallpaper (landscape keys) over the defaults.
    pub wallpaper: Wallpaper,
    /// Its stored pictures (`wallpapers/<sha256>.<ext>`).
    pub backgrounds: Vec<String>,
}

fn imported_views(cfg: &Config) -> Vec<ImportedView> {
    cfg.themes
        .iter()
        .map(|(name, t)| ImportedView {
            name: name.clone(),
            label: t.label.clone(),
            source: t.source.clone(),
            light: t.palette.is_light(),
            theme: crate::theme::theme_of(&t.theme),
            wallpaper: resolve_wallpaper(&[&t.wallpaper], Orientation::Landscape),
            backgrounds: t.backgrounds.clone(),
        })
        .collect()
}

impl PartialEq for Snapshot {
    fn eq(&self, o: &Self) -> bool {
        self.theme == o.theme && self.grid == o.grid && self.tiles == o.tiles
            && self.portrait == o.portrait && self.unplaced == o.unplaced
            && self.wallpaper == o.wallpaper && self.scope == o.scope && self.pages == o.pages
            && self.rev == o.rev && self.device_name == o.device_name
            && self.profile == o.profile && self.profile_name == o.profile_name
            && self.path == o.path && self.locked == o.locked && self.screen == o.screen
            && self.banners == o.banners && self.agents_badge == o.agents_badge
            && self.can_undo == o.can_undo && self.overrides == o.overrides
            && self.lyrics == o.lyrics
            && self.devices == o.devices
            && self.themes == o.themes
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn view(t: &Tile, id: String, pos: [u8; 2], span: [u8; 2]) -> TileView {
    TileView {
        id,
        pos,
        span,
        key: t.id.clone(),
        label: t.label.clone(),
        icon: t.icon.clone(),
        style: t.style.clone(),
        widget: t.widget.clone(),
        has: Has {
            tap: t.on.tap.is_some(),
            long: t.on.long.is_some(),
            double: t.on.double.is_some(),
            hold: t.on.hold.is_some(),
        },
        on: t.on.clone(),
        folder: t.folder.is_some(),
    }
}

fn tile_prefix(nav: &NavState) -> String {
    let mut prefix = nav.profile.clone();
    for id in &nav.folder_stack { prefix.push('/'); prefix.push_str(id); }
    prefix
}

/// The tile on the current level (as `device` sees it) whose snapshot id is `id`.
pub fn tile_by_id<'a>(cfg: &'a Config, device: &str, nav: &NavState, id: &str) -> Option<&'a Tile> {
    let prefix = tile_prefix(nav);
    level(cfg, device, &nav.profile, &nav.folder_stack)?
        .tiles
        .iter()
        .enumerate()
        .find(|(i, t)| id == tile_key_at(t, &prefix, *i))
        .map(|(_, t)| t)
}

struct Layouts {
    grid: Grid,
    tiles: Vec<TileView>,
    portrait: Option<LevelLayout>,
    unplaced: Unplaced,
}

fn layouts(lvl: &Level, prefix: &str) -> Layouts {
    let key = |i: usize| tile_key_at(&lvl.tiles[i], prefix, i);
    let mut tiles = vec![];
    let mut unplaced = Unplaced::default();
    for (i, t) in lvl.tiles.iter().enumerate() {
        match t.pos {
            Some(pos) => tiles.push(view(t, key(i), pos, t.span)),
            None => unplaced.landscape.push(view(t, key(i), [0, 0], t.span)),
        }
    }
    let portrait = lvl.portrait.map(|p| {
        let (placed, rest) = portrait_slots(lvl.tiles, p);
        unplaced.portrait = rest.into_iter().map(|i| view(&lvl.tiles[i], key(i), [0, 0], lvl.tiles[i].span)).collect();
        LevelLayout {
            grid: p.grid,
            tiles: placed.into_iter().map(|(i, pl)| view(&lvl.tiles[i], key(i), pl.pos, pl.span)).collect(),
        }
    });
    Layouts { grid: lvl.grid, tiles, portrait, unplaced }
}

/// Pages `device` can open: shared ones, replaced or extended by its device-only ones.
fn pages(cfg: &Config, device: &str) -> Vec<PageInfo> {
    let mut all: BTreeMap<&str, PageInfo> = BTreeMap::new();
    let shared = cfg.profiles.iter().map(|(k, p)| (k, p, Scope::Shared));
    let own = cfg.device_profiles.get(device).into_iter().flatten().map(|(k, p)| (k, p, Scope::Device));
    for (k, p, scope) in shared.chain(own) {
        let shared = cfg.profiles.contains_key(k);
        all.insert(k, PageInfo { key: k.clone(), name: p.name.clone(), scope, shared });
    }
    all.into_values().collect()
}

/// Render the current level for a session of `device_name`. Tile id = `profile[/folder...]/key`.
/// A stale path (config reloaded) or unknown profile renders as an empty grid.
pub fn build_snapshot(
    cfg: &Config,
    nav: &NavState,
    device_name: &str,
    rev: u64,
    banners: &[Banner],
    agents_badge: u32,
) -> Snapshot {
    let profile = profile_for(cfg, device_name, &nav.profile);
    let lay = match level(cfg, device_name, &nav.profile, &nav.folder_stack) {
        Some(lvl) => layouts(&lvl, &tile_prefix(nav)),
        None => Layouts { grid: Grid { cols: 0, rows: 0 }, tiles: vec![], portrait: None, unplaced: Unplaced::default() },
    };
    let device = cfg.global.devices.get(device_name);
    let theme = resolve_theme_with(&cfg.global.theme, device.and_then(|d| d.theme.as_ref()), |n| cfg.preset_theme(n));

    // Wallpaper layers, least specific first: global preset's default, global, device preset's
    // default, device, page.
    let global_preset_wall = cfg.global.theme.preset.as_deref().and_then(|n| cfg.preset_wallpaper(n));
    let device_preset_wall = device
        .and_then(|d| d.theme.as_ref())
        .and_then(|t| t.preset.as_deref())
        .and_then(|n| cfg.preset_wallpaper(n));
    let layers: Vec<&WallpaperLayer> = [
        global_preset_wall.as_ref(),
        cfg.global.wallpaper.as_ref(),
        device_preset_wall.as_ref(),
        device.and_then(|d| d.wallpaper.as_ref()),
        profile.and_then(|(p, _)| p.wallpaper.as_ref()),
    ]
    .into_iter()
    .flatten()
    .collect();
    let wallpaper = WallpaperSet {
        landscape: resolve_wallpaper(&layers, Orientation::Landscape),
        portrait: resolve_wallpaper(&layers, Orientation::Portrait),
    };
    let device_theme = device.and_then(|d| d.theme.as_ref());
    let mut theme_keys = match device_theme {
        Some(t) if t.preset.is_some() => THEME_KEYS.iter().map(|k| k.to_string()).collect(),
        Some(t) => set_keys(t),
        None => vec![],
    };
    theme_keys.sort();
    let overrides = Overrides {
        theme: theme_keys,
        device_wallpaper: orient_keys(
            &[device_preset_wall.as_ref(), device.and_then(|d| d.wallpaper.as_ref())].into_iter().flatten().collect::<Vec<_>>(),
        ),
        page_wallpaper: orient_keys(&profile.and_then(|(p, _)| p.wallpaper.as_ref()).into_iter().collect::<Vec<_>>()),
    };

    Snapshot {
        theme,
        grid: lay.grid,
        tiles: lay.tiles,
        portrait: lay.portrait,
        unplaced: lay.unplaced,
        wallpaper,
        profile: nav.profile.clone(),
        profile_name: profile.map(|(p, _)| p.name.clone()).unwrap_or_default(),
        scope: profile.map(|(_, s)| s).unwrap_or_default(),
        pages: pages(cfg, device_name),
        rev,
        device_name: device_name.to_string(),
        path: nav.folder_stack.clone(),
        locked: nav.locked,
        screen: nav.screen,
        banners: banners.to_vec(),
        agents_badge,
        can_undo: false,
        server_time_ms: now_ms(),
        overrides,
        lyrics: crate::lyrics::resolve_lyrics(device.and_then(|d| d.lyrics.as_ref())),
        devices: None,
        themes: imported_views(cfg),
    }
}
