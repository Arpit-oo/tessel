use crate::config::{profile_for, Action, Config, Grid, Portrait, PowerCmd, Profile, Tile};
use crate::theme::{ThemeLayer, PRESETS};
use std::collections::HashSet;

fn name(t: &Tile) -> String {
    let at = match (&t.id, t.pos) {
        (Some(id), _) => format!("(id \"{id}\")"),
        (None, Some([x, y])) => format!("at [{x},{y}]"),
        (None, None) => "(not placed)".into(),
    };
    match &t.label {
        Some(l) => format!("\"{l}\" {at}"),
        None => format!("tile {at}"),
    }
}

fn dangerous(a: &Action) -> bool {
    match a {
        Action::Power(PowerCmd::Restart | PowerCmd::Shutdown) | Action::KillActive => true,
        Action::Multi(steps) => steps.iter().any(|s| dangerous(&s.action)),
        _ => false,
    }
}

/// Bounds and overlap for rectangles `(pos, span)`; `who(i)` names rectangle `i` in messages.
fn check_rects(grid: Grid, rects: &[([u8; 2], [u8; 2])], who: impl Fn(usize) -> String) -> Result<(), String> {
    let end = |(p, s): ([u8; 2], [u8; 2])| (p[0] as u16 + s[0] as u16, p[1] as u16 + s[1] as u16);
    for (i, &(pos, span)) in rects.iter().enumerate() {
        if span[0] == 0 || span[1] == 0 {
            return Err(format!("{}: span must be at least [1,1]", who(i)));
        }
        let (x2, y2) = end((pos, span));
        if x2 > grid.cols as u16 || y2 > grid.rows as u16 {
            return Err(format!("{} does not fit in {}x{} grid", who(i), grid.cols, grid.rows));
        }
        for (j, &(upos, uspan)) in rects[..i].iter().enumerate() {
            let (ux2, uy2) = end((upos, uspan));
            if (pos[0] as u16) < ux2 && (upos[0] as u16) < x2 && (pos[1] as u16) < uy2 && (upos[1] as u16) < y2 {
                return Err(format!("{} overlaps {}", who(i), who(j)));
            }
        }
    }
    Ok(())
}

fn validate_portrait(tiles: &[Tile], p: &Portrait) -> Result<(), String> {
    let mut seen = HashSet::new();
    for pl in &p.place {
        if !tiles.iter().any(|t| t.id.as_deref() == Some(pl.id.as_str())) {
            return Err(format!("portrait places unknown tile id \"{}\"", pl.id));
        }
        if !seen.insert(pl.id.as_str()) {
            return Err(format!("portrait places tile \"{}\" more than once", pl.id));
        }
    }
    let rects: Vec<_> = p.place.iter().map(|pl| (pl.pos, pl.span)).collect();
    check_rects(p.grid, &rects, |i| format!("portrait: tile \"{}\"", p.place[i].id))
}

/// Landscape layout (placed tiles), portrait placements, triggers; recursively into folders.
pub fn validate_tiles(grid: Grid, tiles: &[Tile]) -> Result<(), String> {
    let placed: Vec<&Tile> = tiles.iter().filter(|t| t.pos.is_some()).collect();
    let rects: Vec<_> = placed.iter().map(|t| (t.pos.unwrap(), t.span)).collect();
    check_rects(grid, &rects, |i| name(placed[i]))?;
    for t in tiles {
        if t.span[0] == 0 || t.span[1] == 0 {
            return Err(format!("{}: span must be at least [1,1]", name(t)));
        }
        for (trig, a) in [("tap", &t.on.tap), ("long", &t.on.long), ("double", &t.on.double)] {
            if a.as_ref().is_some_and(dangerous) {
                return Err(format!("{}: restart/shutdown is only allowed on `hold`, not `{trig}`", name(t)));
            }
        }
        if let Some(f) = &t.folder {
            validate_tiles(f.grid, &f.tiles).map_err(|e| format!("folder \"{}\": {e}", f.id))?;
            if let Some(p) = &f.portrait {
                validate_portrait(&f.tiles, p).map_err(|e| format!("folder \"{}\": {e}", f.id))?;
            }
        }
    }
    Ok(())
}

/// Tile ids: well-formed and unique across the whole profile (incl. folders).
fn validate_ids<'a>(tiles: &'a [Tile], seen: &mut HashSet<&'a str>) -> Result<(), String> {
    for t in tiles {
        if let Some(id) = &t.id {
            if id.is_empty() || id.contains(['/', ',', '#']) {
                return Err(format!("{}: tile id must be non-empty and not contain '/', ',' or '#'", name(t)));
            }
            if !seen.insert(id) {
                return Err(format!("tile id \"{id}\" is used more than once"));
            }
        }
        if let Some(f) = &t.folder {
            validate_ids(&f.tiles, seen)?;
        }
    }
    Ok(())
}

pub fn validate_profile(p: &Profile) -> Result<(), String> {
    validate_ids(&p.tiles, &mut HashSet::new())?;
    for t in &p.tiles {
        if let Some(crate::config::WidgetKind::LifeWeeks { birth, years }) = &t.widget {
            if !crate::config::valid_birth(birth) {
                return Err(format!("life_weeks birth \"{birth}\" must be a date like 2000-01-31"));
            }
            if !(1..=130).contains(years) {
                return Err(format!("life_weeks years must be between 1 and 130 (got {years})"));
            }
        }
    }
    validate_tiles(p.grid, &p.tiles)?;
    if let Some(port) = &p.portrait {
        validate_portrait(&p.tiles, port)?;
    }
    if let Some(w) = &p.wallpaper {
        crate::wallpaper::validate(w, "wallpaper")?;
    }
    Ok(())
}

fn validate_theme(cfg: &Config, t: &ThemeLayer, at: &str) -> Result<(), String> {
    use crate::omarchy::{builtin, IMPORTED_PREFIX};
    if let Some(p) = &t.preset {
        if let Some(slug) = p.strip_prefix(IMPORTED_PREFIX) {
            if !cfg.themes.contains_key(p.as_str()) {
                return Err(format!("{at}.preset \"{p}\": no imported theme themes/{slug}.toml"));
            }
        } else if !PRESETS.contains(&p.as_str()) && builtin(p).is_none() {
            return Err(format!(
                "{at}.preset \"{p}\" is not one of {}, an Omarchy theme (omarchy-tokyo-night, ...) or an imported theme (imported-<name>)",
                PRESETS.join(", ")
            ));
        }
    }
    if t.tile_opacity.is_some_and(|v| !(0.0..=1.0).contains(&v)) {
        return Err(format!("{at}.tile_opacity must be between 0 and 1"));
    }
    Ok(())
}

/// Cross-file checks: rules and start profiles must name profiles that exist; theme and
/// wallpaper tables must be valid.
pub fn validate_config(cfg: &Config) -> Result<(), String> {
    let g = &cfg.global;
    validate_theme(cfg, &g.theme, "theme")?;
    if let Some(w) = &g.wallpaper {
        crate::wallpaper::validate(w, "wallpaper")?;
    }
    for (i, r) in g.context.iter().enumerate() {
        let anywhere = cfg.profiles.contains_key(&r.profile)
            || cfg.device_profiles.values().any(|m| m.contains_key(&r.profile));
        if !anywhere {
            return Err(format!("[[context]] rule #{} (app \"{}\") names unknown profile \"{}\"", i + 1, r.app, r.profile));
        }
    }
    for (dev, d) in &g.devices {
        let at = format!("devices.\"{dev}\"");
        if let Some(sp) = d.start_profile.as_deref().filter(|p| !p.is_empty()) {
            if profile_for(cfg, dev, sp).is_none() {
                return Err(format!("{at}.start_profile names unknown profile \"{sp}\""));
            }
        }
        if let Some(t) = &d.theme {
            validate_theme(cfg, t, &format!("{at}.theme"))?;
        }
        if let Some(w) = &d.wallpaper {
            crate::wallpaper::validate(w, &format!("{at}.wallpaper"))?;
        }
    }
    Ok(())
}
