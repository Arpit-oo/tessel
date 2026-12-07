use crate::config::{Action, Config, Grid, PowerCmd, Profile, Tile};

fn name(t: &Tile) -> String {
    match &t.label {
        Some(l) => format!("\"{l}\" at [{},{}]", t.pos[0], t.pos[1]),
        None => format!("tile at [{},{}]", t.pos[0], t.pos[1]),
    }
}

fn dangerous(a: &Action) -> bool {
    match a {
        Action::Power(PowerCmd::Restart | PowerCmd::Shutdown) => true,
        Action::Multi(steps) => steps.iter().any(|s| dangerous(&s.action)),
        _ => false,
    }
}

pub fn validate_tiles(grid: Grid, tiles: &[Tile]) -> Result<(), String> {
    for (i, t) in tiles.iter().enumerate() {
        if t.span[0] == 0 || t.span[1] == 0 {
            return Err(format!("{}: span must be at least [1,1]", name(t)));
        }
        let (x2, y2) = (t.pos[0] as u16 + t.span[0] as u16, t.pos[1] as u16 + t.span[1] as u16);
        if x2 > grid.cols as u16 || y2 > grid.rows as u16 {
            return Err(format!("{} does not fit in {}x{} grid", name(t), grid.cols, grid.rows));
        }
        for u in &tiles[..i] {
            let (ux2, uy2) = (u.pos[0] as u16 + u.span[0] as u16, u.pos[1] as u16 + u.span[1] as u16);
            if (t.pos[0] as u16) < ux2 && (u.pos[0] as u16) < x2 && (t.pos[1] as u16) < uy2 && (u.pos[1] as u16) < y2 {
                return Err(format!("{} overlaps {}", name(t), name(u)));
            }
        }
        for (trig, a) in [("tap", &t.on.tap), ("long", &t.on.long), ("double", &t.on.double)] {
            if a.as_ref().is_some_and(dangerous) {
                return Err(format!("{}: restart/shutdown is only allowed on `hold`, not `{trig}`", name(t)));
            }
        }
        if let Some(f) = &t.folder {
            validate_tiles(f.grid, &f.tiles).map_err(|e| format!("folder \"{}\": {e}", f.id))?;
        }
    }
    Ok(())
}

pub fn validate_profile(p: &Profile) -> Result<(), String> {
    validate_tiles(p.grid, &p.tiles)
}

/// Cross-file checks: rules and start profiles must name profiles that exist.
pub fn validate_config(cfg: &Config) -> Result<(), String> {
    for (i, r) in cfg.global.context.iter().enumerate() {
        if !cfg.profiles.contains_key(&r.profile) {
            return Err(format!("[[context]] rule #{} (app \"{}\") names unknown profile \"{}\"", i + 1, r.app, r.profile));
        }
    }
    for (dev, d) in &cfg.global.devices {
        if !d.start_profile.is_empty() && !cfg.profiles.contains_key(&d.start_profile) {
            return Err(format!("devices.{dev}.start_profile names unknown profile \"{}\"", d.start_profile));
        }
    }
    Ok(())
}
