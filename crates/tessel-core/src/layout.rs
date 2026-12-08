//! Placement resolution: which tiles sit where on one level (profile root or folder), per
//! orientation, and the stable key each tile is addressed by.
use crate::config::{profile_for, Config, Grid, Placement, Portrait, Tile};

/// A tile's snapshot/press id: `"{prefix}/{id}"` when it has an `id`, else its landscape
/// position `"{prefix}/{x},{y}"` (the pre-id format, kept so old configs keep their ids).
/// An unplaced tile without an `id` has no position; use [`tile_key_at`] for those.
pub fn tile_key(t: &Tile, prefix: &str) -> String {
    match (&t.id, t.pos) {
        (Some(id), _) => format!("{prefix}/{id}"),
        (None, Some([x, y])) => format!("{prefix}/{x},{y}"),
        (None, None) => format!("{prefix}/#"),
    }
}

/// [`tile_key`], with `index` (position in the level's tile list) naming an unplaced tile
/// without an `id`: `"{prefix}/#{index}"`.
pub fn tile_key_at(t: &Tile, prefix: &str, index: usize) -> String {
    match (&t.id, t.pos) {
        (None, None) => format!("{prefix}/#{index}"),
        _ => tile_key(t, prefix),
    }
}

/// Every tile key in `cfg`: shared and device-only pages, folders included. A key is the same
/// whichever device sees the page, so one set covers all devices.
pub fn all_tile_keys(cfg: &Config) -> std::collections::HashSet<String> {
    fn walk(tiles: &[Tile], prefix: &str, out: &mut std::collections::HashSet<String>) {
        for (i, t) in tiles.iter().enumerate() {
            out.insert(tile_key_at(t, prefix, i));
            if let Some(f) = &t.folder {
                walk(&f.tiles, &format!("{prefix}/{}", f.id), out);
            }
        }
    }
    let mut out = std::collections::HashSet::new();
    let pages = cfg.profiles.iter().chain(cfg.device_profiles.values().flatten());
    for (key, p) in pages {
        walk(&p.tiles, key, &mut out);
    }
    out
}

/// One level of a profile: the root or a folder.
#[derive(Debug, Clone, Copy)]
pub struct Level<'a> {
    pub grid: Grid,
    pub tiles: &'a [Tile],
    pub portrait: Option<&'a Portrait>,
}

/// The level addressed by `stack` (folder ids from the root) of `profile` as `device` sees it.
/// `None` if the profile or path does not exist.
pub fn level<'a>(cfg: &'a Config, device: &str, profile: &str, stack: &[String]) -> Option<Level<'a>> {
    let (p, _) = profile_for(cfg, device, profile)?;
    let mut lvl = Level { grid: p.grid, tiles: &p.tiles, portrait: p.portrait.as_ref() };
    for id in stack {
        let f = lvl.tiles.iter().filter_map(|t| t.folder.as_ref()).find(|f| &f.id == id)?;
        lvl = Level { grid: f.grid, tiles: &f.tiles, portrait: f.portrait.as_ref() };
    }
    Some(lvl)
}

/// Portrait placement of each tile on a level: `(tile index, placement)` for placed tiles, in
/// placement order, and the indices of tiles with no placement.
pub fn portrait_slots<'a>(tiles: &[Tile], portrait: &'a Portrait) -> (Vec<(usize, &'a Placement)>, Vec<usize>) {
    let placed: Vec<(usize, &Placement)> = portrait
        .place
        .iter()
        .filter_map(|pl| tiles.iter().position(|t| t.id.as_deref() == Some(pl.id.as_str())).map(|i| (i, pl)))
        .collect();
    let unplaced = (0..tiles.len()).filter(|i| !placed.iter().any(|(j, _)| j == i)).collect();
    (placed, unplaced)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tile(id: Option<&str>, pos: Option<[u8; 2]>) -> Tile {
        let mut t: Tile = toml::from_str("").unwrap();
        t.id = id.map(Into::into);
        t.pos = pos;
        t
    }

    #[test]
    fn keys() {
        assert_eq!(tile_key(&tile(Some("a"), Some([1, 2])), "p/f"), "p/f/a");
        assert_eq!(tile_key(&tile(None, Some([1, 2])), "p"), "p/1,2");
        assert_eq!(tile_key_at(&tile(None, None), "p", 3), "p/#3");
        assert_eq!(tile_key_at(&tile(Some("z"), None), "p", 3), "p/z");
    }

    #[test]
    fn slots_split_placed_and_unplaced() {
        let tiles = [tile(Some("a"), None), tile(None, Some([0, 0])), tile(Some("c"), None)];
        let p: Portrait = toml::from_str("grid = { cols = 1, rows = 2 }\nplace = [{ id = \"c\", pos = [0, 1] }]").unwrap();
        let (placed, unplaced) = portrait_slots(&tiles, &p);
        assert_eq!(placed.iter().map(|(i, pl)| (*i, pl.pos)).collect::<Vec<_>>(), [(2, [0, 1])]);
        assert_eq!(unplaced, [0, 1]);
    }
}
