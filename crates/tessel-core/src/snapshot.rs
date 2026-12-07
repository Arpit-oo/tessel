use crate::config::{Config, Grid, Theme, Tile, TileStyle, WidgetKind};
use crate::nav::{level_tiles, NavState, Screen};
use serde::Serialize;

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
    pub id: String,
    pub pos: [u8; 2],
    pub span: [u8; 2],
    pub label: Option<String>,
    pub icon: Option<String>,
    pub style: Option<TileStyle>,
    pub widget: Option<WidgetKind>,
    pub has: Has,
}

#[derive(Debug, Clone, Serialize)]
pub struct Snapshot {
    pub theme: Theme,
    pub grid: Grid,
    pub tiles: Vec<TileView>,
    /// Profile key (file stem).
    pub profile: String,
    /// Profile display name.
    pub profile_name: String,
    /// Folder ids from the profile root to the current level.
    pub path: Vec<String>,
    pub locked: bool,
    pub screen: Screen,
    pub banners: Vec<Banner>,
    pub agents_badge: u32,
    /// Wall clock at build time; ignored by `==` so it never forces a re-broadcast.
    pub server_time_ms: u64,
}

impl PartialEq for Snapshot {
    fn eq(&self, o: &Self) -> bool {
        self.theme == o.theme && self.grid == o.grid && self.tiles == o.tiles
            && self.profile == o.profile && self.profile_name == o.profile_name
            && self.path == o.path && self.locked == o.locked && self.screen == o.screen
            && self.banners == o.banners && self.agents_badge == o.agents_badge
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn view(t: &Tile, prefix: &str) -> TileView {
    TileView {
        id: format!("{prefix}/{},{}", t.pos[0], t.pos[1]),
        pos: t.pos,
        span: t.span,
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
    }
}

fn tile_prefix(nav: &NavState) -> String {
    let mut prefix = nav.profile.clone();
    for id in &nav.folder_stack { prefix.push('/'); prefix.push_str(id); }
    prefix
}

/// The tile on the current level whose snapshot id is `id`.
pub fn tile_by_id<'a>(cfg: &'a Config, nav: &NavState, id: &str) -> Option<&'a Tile> {
    let prefix = tile_prefix(nav);
    level_tiles(cfg, &nav.profile, &nav.folder_stack)?
        .iter()
        .find(|t| id == format!("{prefix}/{},{}", t.pos[0], t.pos[1]))
}

/// Render the current level. Tile id = `profile[/folder...]/x,y`.
/// A stale path (config reloaded) or unknown profile renders as an empty grid.
pub fn build_snapshot(cfg: &Config, nav: &NavState, banners: &[Banner], agents_badge: u32) -> Snapshot {
    let profile = cfg.profiles.get(&nav.profile);
    let (grid, tiles) = match (profile, level_tiles(cfg, &nav.profile, &nav.folder_stack)) {
        (Some(p), Some(tiles)) => {
            let mut grid = p.grid;
            // Folder grid: the last folder on the path.
            if !nav.folder_stack.is_empty() {
                let mut lvl: &[Tile] = &p.tiles;
                for id in &nav.folder_stack {
                    let f = lvl.iter().filter_map(|t| t.folder.as_ref()).find(|f| &f.id == id).unwrap();
                    grid = f.grid;
                    lvl = &f.tiles;
                }
            }
            let prefix = tile_prefix(nav);
            (grid, tiles.iter().map(|t| view(t, &prefix)).collect())
        }
        _ => (Grid { cols: 0, rows: 0 }, vec![]),
    };
    Snapshot {
        theme: cfg.global.theme.clone(),
        grid,
        tiles,
        profile: nav.profile.clone(),
        profile_name: profile.map(|p| p.name.clone()).unwrap_or_default(),
        path: nav.folder_stack.clone(),
        locked: nav.locked,
        screen: nav.screen,
        banners: banners.to_vec(),
        agents_badge,
        server_time_ms: now_ms(),
    }
}
