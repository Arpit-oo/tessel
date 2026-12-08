//! Edit ops on the TOML files: format preservation, validation, history and per-device undo.
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tessel_core::config::{Grid, WallKind};
use tessel_host::app::AppState;
use tessel_host::devices::DeviceId;
use tessel_host::edit::{self, EditOp};
use tokio_tungstenite::tungstenite::Message;

const STALE: &str = "Changed elsewhere — try again";

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/edit").join(name)
}

/// Copy a fixture (line endings normalised to `\n`, whatever git checked out) into `to`.
fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let dst = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &dst);
        } else {
            let text = std::fs::read_to_string(e.path()).unwrap().replace("\r\n", "\n");
            std::fs::write(dst, text).unwrap();
        }
    }
}

struct Env {
    dir: tempfile::TempDir,
    st: Arc<AppState>,
    tab: DeviceId,
}

impl Env {
    fn new(fixture_name: &str) -> Self {
        Self::with_device(fixture_name, "Tab")
    }

    fn with_device(fixture_name: &str, device: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        copy_dir(&fixture(fixture_name), dir.path());
        let cfg = tessel_core::load_dir(dir.path()).expect("fixture loads");
        let st = AppState::new(dir.path().to_path_buf(), cfg, None).unwrap();
        let (tab, _) = st.devices.add(device).unwrap();
        Env { dir, st, tab }
    }

    fn device(&self, name: &str) -> DeviceId {
        self.st.devices.add(name).unwrap().0
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.dir.path().join(rel)
    }

    fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.path(rel)).unwrap()
    }

    fn rev(&self) -> u64 {
        self.st.config.load().rev
    }

    /// Apply `op` (wire JSON) as `dev` at the current revision.
    fn edit_as(&self, dev: &DeviceId, op: Value) -> Result<(), String> {
        let op: EditOp = serde_json::from_value(op).expect("op parses");
        edit::apply(&self.st, dev, self.rev(), op).map(|_| ())
    }

    fn edit(&self, op: Value) -> Result<(), String> {
        self.edit_as(&self.tab, op)
    }

    fn cfg(&self) -> tessel_core::Config {
        tessel_core::load_dir(self.dir.path()).expect("config on disk is valid")
    }
}

fn tile<'a>(p: &'a tessel_core::config::Profile, label: &str) -> &'a tessel_core::config::Tile {
    p.tiles.iter().find(|t| t.label.as_deref() == Some(label)).unwrap_or_else(|| panic!("no tile {label}"))
}

fn placement(p: &tessel_core::config::Profile, id: &str) -> Option<([u8; 2], [u8; 2])> {
    p.portrait.as_ref().unwrap().place.iter().find(|pl| pl.id == id).map(|pl| (pl.pos, pl.span))
}

#[test]
fn move_tile_updates_pos() {
    let e = Env::new("basic");
    let rev = e.rev();
    e.edit(json!({"op":"move","profile":"home","orientation":"landscape","id":"home/vol","pos":[0,1]})).unwrap();
    let cfg = e.cfg();
    assert_eq!(tile(&cfg.profiles["home"], "Apps").pos, Some([1, 0]));
    assert_eq!(cfg.profiles["home"].tiles[2].pos, Some([0, 1]));
    // The edit was hot-reloaded and bumped the revision.
    assert_eq!(e.st.config.load().profiles["home"].tiles[2].pos, Some([0, 1]));
    assert!(e.rev() > rev);
}

#[test]
fn edit_preserves_comments_and_folder_tables() {
    let e = Env::new("basic");
    let before = e.read("profiles/home.toml");
    e.edit(json!({"op":"move","profile":"home","orientation":"landscape","id":"home/0,0","pos":[0,1]})).unwrap();
    let expected = before.replacen(
        "pos = [0, 0]\nlabel = \"Build\"\non.tap = { hotkey = \"ctrl+shift+b\" }   # VS build\n",
        "pos = [0, 1]\nlabel = \"Build\"\non.tap = { hotkey = \"ctrl+shift+b\" }   # VS build\nid = \"build\"\n",
        1,
    );
    assert_ne!(expected, before);
    assert_eq!(e.read("profiles/home.toml"), expected);

    // A folder-level edit keeps the folder table and its comment too.
    e.edit(json!({"op":"move","profile":"home","orientation":"landscape","folder":["apps"],"id":"home/apps/0,0","pos":[1,0]}))
        .unwrap();
    let after = e.read("profiles/home.toml");
    assert!(after.contains("[tile.folder]\nid = \"apps\"\ngrid = { cols = 2, rows = 1 }\n\n# inside the folder\n[[tile.folder.tile]]\npos = [1, 0]\nlabel = \"Term\""), "{after}");
    assert!(after.contains("id = \"term\""), "{after}");
    assert!(after.starts_with("# Home page — written by hand\nname = \"Home\"\ngrid = { cols = 4, rows = 2 }  # wide\n"));
}

#[test]
fn edit_keeps_crlf_line_endings() {
    let e = Env::new("basic");
    let crlf = e.read("profiles/home.toml").replace('\n', "\r\n");
    std::fs::write(e.path("profiles/home.toml"), &crlf).unwrap();
    e.edit(json!({"op":"move","profile":"home","orientation":"landscape","id":"home/vol","pos":[0,1]})).unwrap();
    assert_eq!(e.read("profiles/home.toml"), crlf.replacen("pos = [3, 0]", "pos = [0, 1]", 1));
    e.edit(json!({"op":"move","profile":"home","orientation":"landscape","id":"home/0,0","pos":[1,1]})).unwrap();
    let after = e.read("profiles/home.toml");
    assert!(after.contains("# VS build\r\nid = \"build\"\r\n"), "{after:?}");
    assert!(!after.replace("\r\n", "").contains('\n'), "only CRLF line endings: {after:?}");
}

#[test]
fn portrait_edit_seeds_from_transpose() {
    let e = Env::new("basic");
    // The client addresses the id-less tile by its position id, as in the snapshot it saw.
    e.edit(json!({"op":"move","profile":"home","orientation":"portrait","id":"home/0,0","pos":[1,0]})).unwrap();
    let cfg = e.cfg();
    let p = &cfg.profiles["home"];
    let port = p.portrait.as_ref().expect("portrait seeded");
    assert_eq!(port.grid, Grid { cols: 2, rows: 4 });
    assert_eq!(placement(p, "build"), Some(([1, 0], [1, 1])));
    assert_eq!(placement(p, "apps"), Some(([0, 1], [1, 2])));
    assert_eq!(placement(p, "vol"), Some(([0, 3], [1, 1])));
    assert_eq!(port.place.len(), 3, "the unplaced tile stays unplaced");
    // Landscape untouched.
    assert_eq!(p.tiles[0].pos, Some([0, 0]));

    // Same inside a folder (a 2x1 folder grid is wide too).
    e.edit(json!({"op":"move","profile":"home","orientation":"portrait","folder":["apps"],"id":"home/apps/0,0","pos":[0,1]}))
        .unwrap();
    let cfg = e.cfg();
    let f = tile(&cfg.profiles["home"], "Apps").folder.as_ref().unwrap();
    let port = f.portrait.as_ref().unwrap();
    assert_eq!((port.grid, port.place[0].id.as_str(), port.place[0].pos), (Grid { cols: 1, rows: 2 }, "term", [0, 1]));
}

#[test]
fn resize_into_occupied_rejected() {
    let e = Env::new("basic");
    let before = e.read("profiles/home.toml");
    let err = e.edit(json!({"op":"resize","profile":"home","orientation":"landscape","id":"home/0,0","span":[2,1]})).unwrap_err();
    assert!(err.contains("overlaps"), "{err}");
    assert_eq!(e.read("profiles/home.toml"), before);
}

#[test]
fn swap_same_size() {
    let e = Env::new("basic");
    e.edit(json!({"op":"swap","profile":"home","orientation":"landscape","a":"home/0,0","b":"home/vol"})).unwrap();
    let cfg = e.cfg();
    assert_eq!(tile(&cfg.profiles["home"], "Build").pos, Some([3, 0]));
    assert_eq!(cfg.profiles["home"].tiles[2].pos, Some([0, 0]));
}

#[test]
fn add_tile_assigns_unique_id_and_places_other_orientation() {
    let e = Env::new("portrait");
    let add = |o: &str, pos: [u8; 2]| {
        e.edit(json!({"op":"add_tile","profile":"home","orientation":o,"pos":pos,"span":[1,1],
            "tile":{"label":"Build","on":{"tap":{"hotkey":"ctrl+n"}}}}))
    };
    add("landscape", [1, 0]).unwrap();
    let cfg = e.cfg();
    let p = &cfg.profiles["home"];
    let t = &p.tiles[1];
    assert_eq!((t.id.as_deref(), t.pos), (Some("build-2"), Some([1, 0])));
    assert_eq!(placement(p, "build-2"), Some(([0, 1], [1, 1])), "first free portrait cell");

    add("portrait", [0, 2]).unwrap();
    let cfg = e.cfg();
    let p = &cfg.profiles["home"];
    assert_eq!((p.tiles[2].id.as_deref(), p.tiles[2].pos), (Some("build-3"), Some([2, 0])));
    assert_eq!(placement(p, "build-3"), Some(([0, 2], [1, 1])));

    // Both full: a landscape add with no free landscape cell is refused by validation...
    assert!(add("landscape", [0, 0]).unwrap_err().contains("overlaps"));
    // ...and one added after growing the landscape grid lands in the portrait tray.
    e.edit(json!({"op":"set_grid","profile":"home","orientation":"landscape","cols":4,"rows":1})).unwrap();
    add("landscape", [3, 0]).unwrap();
    let cfg = e.cfg();
    let p = &cfg.profiles["home"];
    assert_eq!(p.tiles[3].pos, Some([3, 0]));
    assert_eq!(placement(p, p.tiles[3].id.as_deref().unwrap()), None);
}

#[test]
fn delete_tile_removes_everywhere() {
    let e = Env::new("portrait");
    e.edit(json!({"op":"delete_tile","profile":"home","orientation":"landscape","id":"home/build"})).unwrap();
    let cfg = e.cfg();
    let p = &cfg.profiles["home"];
    assert!(p.tiles.is_empty());
    assert!(p.portrait.as_ref().unwrap().place.is_empty());
}

#[test]
fn set_grid_shrink_unplaces() {
    let e = Env::new("basic");
    e.edit(json!({"op":"set_grid","profile":"home","orientation":"landscape","cols":2,"rows":2})).unwrap();
    let cfg = e.cfg();
    let p = &cfg.profiles["home"];
    assert_eq!(p.grid, Grid { cols: 2, rows: 2 });
    assert_eq!(tile(p, "Build").pos, Some([0, 0]));
    assert_eq!(tile(p, "Apps").pos, None, "2-wide tile at x=1 no longer fits");
    assert_eq!(p.tiles[2].pos, None);
    assert_eq!(p.tiles.len(), 4, "nothing deleted");
    assert!(e.read("profiles/home.toml").contains("grid = { cols = 2, rows = 2 }  # wide\n"));
}

#[test]
fn stale_rev_rejected() {
    let e = Env::new("basic");
    let other = e.device("Phone");
    let seen = e.rev();
    let op = |pos: [u8; 2]| -> EditOp {
        serde_json::from_value(json!({"op":"move","profile":"home","orientation":"landscape","id":"home/vol","pos":pos})).unwrap()
    };
    let new_rev = edit::apply(&e.st, &e.tab, seen, op([0, 1])).unwrap();
    assert_eq!(new_rev, e.rev(), "apply returns the revision of the edited config");
    let after_first = e.read("profiles/home.toml");
    // The phone still holds the old revision.
    assert_eq!(edit::apply(&e.st, &other, seen, op([1, 1])).unwrap_err(), STALE);
    assert_eq!(e.read("profiles/home.toml"), after_first);
    // A quick second edit made with the returned revision (before any snapshot) is accepted.
    let rev3 = edit::apply(&e.st, &e.tab, new_rev, op([1, 1])).unwrap();
    assert!(rev3 > new_rev);
    // So is an undo, which also reports the new revision.
    let rev4 = edit::undo(&e.st, &e.tab).unwrap();
    assert_eq!(rev4, e.rev());
}

#[test]
fn invalid_edit_leaves_file_untouched() {
    let e = Env::new("basic");
    let before = e.read("profiles/home.toml");
    let err = e
        .edit(json!({"op":"update_tile","profile":"home","orientation":"landscape","id":"home/0,0",
            "patch":{"on":{"tap":{"power":"shutdown"}}}}))
        .unwrap_err();
    assert!(err.contains("only allowed on `hold`"), "{err}");
    assert_eq!(e.read("profiles/home.toml"), before);
    assert!(!edit::can_undo(&e.st, &e.tab));
    // The same action on hold is fine.
    e.edit(json!({"op":"update_tile","profile":"home","orientation":"landscape","id":"home/0,0",
        "patch":{"on":{"hold":{"power":"shutdown"}},"label":"Off","icon":null}}))
        .unwrap();
    let cfg = e.cfg();
    let t = tile(&cfg.profiles["home"], "Off");
    assert!(t.on.hold.is_some() && t.on.tap.is_none());
}

/// The card editor sends actions back in the shape the snapshot gave them (TileView `on`).
#[test]
fn snapshot_action_shapes_save_back() {
    let e = Env::new("basic");
    let on = json!({
        "tap": {"launch": {"path": "C:/x.exe", "args": []}},
        "long": "back",
        "double": {"timer": {"minutes": 5}},
        "hold": {"multi": [{"action": {"hotkey": "ctrl+c"}, "delay_ms": 0}, {"action": {"text": "x"}, "delay_ms": 50}]},
    });
    e.edit(json!({"op":"update_tile","profile":"home","orientation":"landscape","id":"home/0,0",
        "patch":{"on": on, "widget": {"kind":"gauge","metric":"gpu"}, "style": {"image":"ab.png","glass":false}}}))
        .unwrap();
    let cfg = e.cfg();
    let t = tile(&cfg.profiles["home"], "Build");
    // Serialising the loaded tile gives back what was sent (round trip through TOML).
    let mut sent = on.clone();
    sent["tap"]["launch"]["args"] = json!([]);
    assert_eq!(serde_json::to_value(&t.on).unwrap(), sent);
    assert!(t.widget.is_some());
}

#[test]
fn fork_and_unfork_page() {
    let e = Env::new("basic");
    let shared = e.read("profiles/home.toml");
    e.edit(json!({"op":"fork_page","profile":"home"})).unwrap();
    assert_eq!(e.read("devices/Tab/profiles/home.toml"), shared);
    assert!(e.cfg().device_profiles["Tab"].contains_key("home"));

    // Tile edits now go to this device's copy only.
    e.edit(json!({"op":"move","profile":"home","orientation":"landscape","id":"home/vol","pos":[0,1]})).unwrap();
    assert_eq!(e.read("profiles/home.toml"), shared);
    assert_eq!(e.cfg().device_profiles["Tab"]["home"].tiles[2].pos, Some([0, 1]));

    e.edit(json!({"op":"unfork_page","profile":"home"})).unwrap();
    assert!(!e.path("devices/Tab/profiles/home.toml").exists());
    assert!(e.cfg().device_profiles.is_empty());
}

#[test]
fn fork_page_for_odd_device_name() {
    let name = "Arpit's Tab: A8.";
    let e = Env::with_device("basic", name);
    e.edit(json!({"op":"fork_page","profile":"home"})).unwrap();
    assert!(e.path("devices/Arpit's Tab%3A A8%2E/profiles/home.toml").exists());
    e.edit(json!({"op":"rename_page","profile":"home","name":"Mine \"really\""})).unwrap();
    e.edit(json!({"op":"set_theme","scope":"device","preset":null,"patch":{"accent":"#00ff00"}})).unwrap();
    let cfg = e.cfg();
    assert_eq!(cfg.device_profiles[name]["home"].name, "Mine \"really\"");
    assert_eq!(cfg.profiles["home"].name, "Home");
    assert_eq!(cfg.global.devices[name].theme.as_ref().unwrap().accent.as_deref(), Some("#00ff00"));
    // Device-only new page lands in the same folder.
    e.edit(json!({"op":"add_page","name":"Games!","device_only":true})).unwrap();
    assert_eq!(e.cfg().device_profiles[name]["games"].name, "Games!");
}

#[test]
fn set_theme_preset_clears_explicit_keys() {
    let e = Env::new("basic");
    e.edit(json!({"op":"set_theme","scope":"global","preset":"mono","patch":{"gap":4}})).unwrap();
    let cfg = e.cfg();
    let t = &cfg.global.theme;
    assert_eq!(t.preset.as_deref(), Some("mono"));
    assert_eq!(t.gap, Some(4));
    assert_eq!((t.accent.as_deref(), t.radius), (None, None));
    let text = e.read("tessel.toml");
    assert!(text.starts_with("# Tessel global settings\n[theme]\n"), "{text}");
    assert!(text.contains("[devices.default]\nstart_profile = \"home\"\n"), "{text}");
    // Without a preset, a patch only touches its keys.
    e.edit(json!({"op":"set_theme","scope":"global","preset":null,"patch":{"radius":8,"gap":null}})).unwrap();
    let t = e.cfg().global.theme;
    assert_eq!((t.preset.as_deref(), t.radius, t.gap), (Some("mono"), Some(8), None));
}

#[test]
fn set_theme_preset_clears_scope_wallpaper_in_one_undo_step() {
    let e = Env::new("basic");
    e.edit(json!({"op":"set_wallpaper","scope":"global","profile":null,"orientation":null,"patch":{"kind":"color","color":"#101010"}})).unwrap();
    e.edit(json!({"op":"set_wallpaper","scope":"global","profile":null,"orientation":"portrait","patch":{"kind":"image","image":"a.jpg"}})).unwrap();
    e.edit(json!({"op":"set_wallpaper","scope":"device","profile":null,"orientation":null,"patch":{"dim":0.6}})).unwrap();
    let before = e.read("tessel.toml");

    // Global preset: the global [wallpaper] (and its sub-tables) go; the device's stays.
    e.edit(json!({"op":"set_theme","scope":"global","preset":"moss","patch":{}})).unwrap();
    let cfg = e.cfg();
    assert!(cfg.global.wallpaper.is_none());
    assert_eq!(cfg.global.devices["Tab"].wallpaper.as_ref().unwrap().dim, Some(0.6));

    // One undo restores theme and wallpaper together.
    edit::undo(&e.st, &e.tab).unwrap();
    assert_eq!(e.read("tessel.toml"), before);

    // Device preset: only the device's wallpaper goes.
    e.edit(json!({"op":"set_theme","scope":"device","preset":"synth","patch":{}})).unwrap();
    let cfg = e.cfg();
    assert!(cfg.global.devices["Tab"].wallpaper.is_none());
    assert!(cfg.global.wallpaper.is_some());
    // A plain patch never touches wallpaper.
    e.edit(json!({"op":"set_theme","scope":"global","preset":null,"patch":{"gap":3}})).unwrap();
    assert!(e.cfg().global.wallpaper.is_some());
}

#[test]
fn set_wallpaper_device_portrait() {
    let e = Env::new("basic");
    e.edit(json!({"op":"set_wallpaper","scope":"device","profile":null,"orientation":"portrait",
        "patch":{"kind":"color","color":"#112233","dim":0.5}}))
        .unwrap();
    e.edit(json!({"op":"set_wallpaper","scope":"page","profile":"home","orientation":null,"patch":{"kind":"live","live":"orbs"}}))
        .unwrap();
    let cfg = e.cfg();
    let w = cfg.global.devices["Tab"].wallpaper.as_ref().unwrap();
    let p = w.portrait.as_ref().unwrap();
    assert_eq!((p.kind, p.color.as_deref(), p.dim), (Some(WallKind::Color), Some("#112233"), Some(0.5)));
    assert!(w.kind.is_none() && w.landscape.is_none());
    assert_eq!(cfg.profiles["home"].wallpaper.as_ref().unwrap().kind, Some(WallKind::Live));
    assert!(e.read("tessel.toml").contains("[devices.Tab.wallpaper.portrait]\n"));
    // A page wallpaper with only an orientation sub-table is accepted by the model.
    e.edit(json!({"op":"set_wallpaper","scope":"page","profile":"media","orientation":"portrait","patch":{"kind":"color","color":"#000"}}))
        .unwrap();
    e.edit(json!({"op":"set_wallpaper","scope":"page","profile":"home","orientation":"landscape","patch":{"kind":"none"}}))
        .unwrap();
    let cfg = e.cfg();
    let w = cfg.profiles["media"].wallpaper.as_ref().unwrap();
    assert!(w.kind.is_none() && w.landscape.is_none());
    assert_eq!(w.portrait.as_ref().unwrap().kind, Some(WallKind::Color));
    assert!(e.read("profiles/media.toml").contains("wallpaper = { portrait = { "));
}

#[test]
fn set_wallpaper_both_clears_those_keys_from_orientation_sub_tables() {
    let e = Env::new("basic");
    let w = |o: &str, patch: Value| {
        let o = if o.is_empty() { Value::Null } else { json!(o) };
        e.edit(json!({"op":"set_wallpaper","scope":"global","profile":null,"orientation":o,"patch":patch})).unwrap();
    };
    w("portrait", json!({"kind":"image","image":"a.jpg","dim":0.7}));
    w("landscape", json!({"kind":"live"}));
    w("", json!({"dim":0.2}));
    // "Both": base key set, and the portrait dim that would still win is gone; other keys stay.
    let g = e.cfg().global.wallpaper.unwrap();
    assert_eq!(g.dim, Some(0.2));
    let p = g.portrait.as_ref().unwrap();
    assert_eq!((p.dim, p.kind, p.image.as_deref()), (None, Some(WallKind::Image), Some("a.jpg")));
    // A "Both" kind change empties the landscape sub-table, which goes away.
    w("", json!({"kind":"gradient","gradient":["#000000","#ffffff"]}));
    let g = e.cfg().global.wallpaper.unwrap();
    assert!(g.landscape.is_none(), "{}", e.read("tessel.toml"));
    assert_eq!(g.portrait.as_ref().unwrap().kind, None);
    assert_eq!(g.portrait.as_ref().unwrap().image.as_deref(), Some("a.jpg"));
    // Resolved: both orientations show what "Both" wrote.
    let cfg = e.cfg();
    let layers = [cfg.global.wallpaper.as_ref().unwrap()];
    for o in [tessel_core::Orientation::Landscape, tessel_core::Orientation::Portrait] {
        let r = tessel_core::resolve_wallpaper(&layers, o);
        assert_eq!((r.kind, r.dim), (WallKind::Gradient, 0.2));
    }
    // Same for an inline page wallpaper.
    e.edit(json!({"op":"set_wallpaper","scope":"page","profile":"home","orientation":"portrait","patch":{"blur":5,"kind":"color"}})).unwrap();
    e.edit(json!({"op":"set_wallpaper","scope":"page","profile":"home","orientation":null,"patch":{"blur":2}})).unwrap();
    let pw = e.cfg().profiles["home"].wallpaper.clone().unwrap();
    assert_eq!((pw.blur, pw.portrait.as_ref().unwrap().blur, pw.portrait.as_ref().unwrap().kind), (Some(2), None, Some(WallKind::Color)));
    // One edit = one undo step.
    edit::undo(&e.st, &e.tab).unwrap();
    assert_eq!(e.cfg().profiles["home"].wallpaper.clone().unwrap().portrait.unwrap().blur, Some(5));
}

#[test]
fn undo_own_edit() {
    let e = Env::new("basic");
    let before = e.read("profiles/home.toml");
    assert!(!edit::can_undo(&e.st, &e.tab));
    e.edit(json!({"op":"move","profile":"home","orientation":"landscape","id":"home/0,0","pos":[0,1]})).unwrap();
    e.edit(json!({"op":"fork_page","profile":"media"})).unwrap();
    assert!(edit::can_undo(&e.st, &e.tab));
    edit::undo(&e.st, &e.tab).unwrap();
    assert!(!e.path("devices/Tab/profiles/media.toml").exists());
    edit::undo(&e.st, &e.tab).unwrap();
    assert_eq!(e.read("profiles/home.toml"), before);
    assert_eq!(e.st.config.load().profiles["home"].tiles[0].pos, Some([0, 0]));
    assert!(!edit::can_undo(&e.st, &e.tab));
    assert!(edit::undo(&e.st, &e.tab).is_err());
}

#[test]
fn undo_refused_after_foreign_change() {
    let e = Env::new("basic");
    let phone = e.device("Phone");
    e.edit(json!({"op":"move","profile":"home","orientation":"landscape","id":"home/vol","pos":[0,1]})).unwrap();
    e.edit_as(&phone, json!({"op":"move","profile":"home","orientation":"landscape","id":"home/0,0","pos":[1,1]})).unwrap();
    let now = e.read("profiles/home.toml");
    assert_eq!(edit::undo(&e.st, &e.tab).unwrap_err(), "Changed elsewhere — can't undo");
    assert_eq!(e.read("profiles/home.toml"), now);
    // The phone's own edit is still its latest, so it can undo it.
    edit::undo(&e.st, &phone).unwrap();

    // A hand edit counts as a foreign change too.
    e.edit(json!({"op":"rename_page","profile":"media","name":"Music"})).unwrap();
    std::fs::write(e.path("profiles/media.toml"), "name = \"Hand\"\ngrid = { cols = 2, rows = 1 }\n").unwrap();
    assert_eq!(edit::undo(&e.st, &e.tab).unwrap_err(), "Changed elsewhere — can't undo");
}

#[test]
fn undo_skips_unreadable_history_entry() {
    let e = Env::new("basic");
    let before = e.read("profiles/home.toml");
    e.edit(json!({"op":"move","profile":"home","orientation":"landscape","id":"home/vol","pos":[0,1]})).unwrap();
    // A newer entry for this device that does not parse.
    let bad = e.path("history").join(format!("99999999999999999999-{}.json", e.tab.0));
    std::fs::write(&bad, "{ not json").unwrap();
    assert!(edit::can_undo(&e.st, &e.tab));
    edit::undo(&e.st, &e.tab).unwrap();
    assert!(!bad.exists(), "the bad entry is dropped");
    assert_eq!(e.read("profiles/home.toml"), before, "the readable entry before it was undone");
    assert!(!edit::can_undo(&e.st, &e.tab));
}

#[test]
fn history_entries_are_written_whole_and_unreadable_ones_kept() {
    let e = Env::new("basic");
    e.edit(json!({"op":"move","profile":"home","orientation":"landscape","id":"home/vol","pos":[0,1]})).unwrap();
    let names = || -> Vec<String> {
        let mut v: Vec<_> = std::fs::read_dir(e.path("history")).unwrap().map(|d| d.unwrap().file_name().into_string().unwrap()).collect();
        v.sort();
        v
    };
    // Written via temp file + rename: only the finished entry is left.
    let after_edit = names();
    assert_eq!(after_edit.len(), 1, "{after_edit:?}");
    assert!(after_edit[0].ends_with(".json"), "{after_edit:?}");

    // A newer entry mid-write (another session's temp file) is invisible and left alone.
    let tmp = e.path("history").join(format!("99999999999999999998-{}.json.tmp", e.tab.0));
    std::fs::write(&tmp, "{ \"device\": ").unwrap();
    let (path, _) = edit::history::latest(&e.st.config_dir, &e.tab).unwrap();
    assert!(path.ends_with(&after_edit[0]));
    assert!(tmp.exists(), "a temp file is never deleted by a reader");

    // A newer entry that can't be read (not a parse error) is not proof of damage: it is kept, and
    // nothing older is offered past it.
    let locked = e.path("history").join(format!("99999999999999999999-{}.json", e.tab.0));
    std::fs::create_dir(&locked).unwrap();
    assert!(!edit::can_undo(&e.st, &e.tab));
    assert!(locked.exists(), "an unreadable entry is not deleted");
    assert!(e.path("history").join(&after_edit[0]).exists());
    std::fs::remove_dir(&locked).unwrap();
    assert!(edit::can_undo(&e.st, &e.tab));
}

#[test]
fn undo_that_fails_validation_is_dropped() {
    let e = Env::new("basic");
    e.edit(json!({"op":"add_page","name":"Extra","device_only":false})).unwrap();
    // A hand edit elsewhere now depends on the page the undo would delete.
    let g = e.read("tessel.toml") + "\n[[context]]\napp = \"x.exe\"\nprofile = \"extra\"\n";
    std::fs::write(e.path("tessel.toml"), g).unwrap();
    let err = edit::undo(&e.st, &e.tab).unwrap_err();
    assert!(err.contains("unknown profile \"extra\""), "{err}");
    assert!(e.path("profiles/extra.toml").exists(), "nothing written");
    assert!(!edit::can_undo(&e.st, &e.tab), "the entry was dropped, so undo is not stuck");
    assert_eq!(edit::undo(&e.st, &e.tab).unwrap_err(), "Nothing to undo");
}

#[test]
fn delete_page_never_leaves_a_device_without_pages() {
    let e = Env::new("basic");
    let _phone = e.device("Phone");
    // Tab has a page of its own, so it alone would still have one.
    e.edit(json!({"op":"add_page","name":"Mine","device_only":true})).unwrap();
    e.edit(json!({"op":"delete_page","profile":"media"})).unwrap();
    let before = e.read("profiles/home.toml");
    // Deleting the last shared page would leave Phone (and the shared set) with nothing.
    assert_eq!(e.edit(json!({"op":"delete_page","profile":"home"})).unwrap_err(), "Can't delete the last page");
    assert_eq!(e.read("profiles/home.toml"), before);
    // Tab's own page can go: every device still sees `home`.
    e.edit(json!({"op":"delete_page","profile":"mine"})).unwrap();
    assert!(e.cfg().device_profiles.is_empty());
}

#[test]
fn history_keeps_50() {
    let e = Env::new("basic");
    for i in 0..55u8 {
        e.edit(json!({"op":"move","profile":"home","orientation":"landscape","id":"home/vol","pos":[3, (i + 1) % 2]})).unwrap();
    }
    let entries: Vec<_> = std::fs::read_dir(e.path("history")).unwrap().map(|d| d.unwrap().path()).collect();
    assert_eq!(entries.len(), 50);
    let entry: Value = serde_json::from_str(&std::fs::read_to_string(&entries[0]).unwrap()).unwrap();
    assert_eq!(entry["device"], e.tab.0.as_str());
    assert_eq!(entry["op"]["op"], "move");
    assert_eq!(entry["files"][0]["path"], "profiles/home.toml");
}

#[test]
fn page_ops() {
    let e = Env::new("basic");
    e.edit(json!({"op":"add_page","name":"Media","device_only":false})).unwrap();
    let cfg = e.cfg();
    assert_eq!(cfg.profiles["media-2"].name, "Media");
    e.edit(json!({"op":"delete_page","profile":"media-2"})).unwrap();
    e.edit(json!({"op":"delete_page","profile":"media"})).unwrap();
    assert_eq!(e.edit(json!({"op":"delete_page","profile":"home"})).unwrap_err(), "Can't delete the last page");
    assert!(e.edit(json!({"op":"delete_page","profile":"../tessel"})).is_err());
}

type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// Next text message of type `t`.
async fn recv(ws: &mut Ws, t: &str) -> Value {
    loop {
        let m = tokio::time::timeout(Duration::from_secs(5), ws.next()).await.unwrap().unwrap().unwrap();
        if let Message::Text(text) = m {
            let v: Value = serde_json::from_str(text.as_str()).unwrap();
            if v["t"] == t {
                return v;
            }
        }
    }
}

#[tokio::test]
async fn edit_over_ws_replies() {
    let dir = tempfile::tempdir().unwrap();
    copy_dir(&fixture("basic"), dir.path());
    let h = tessel_host::server::spawn_test(dir.path()).await;
    let (_, token) = h.state.devices.add("Tab").unwrap();
    let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://{}/ws?token={token}", h.lan)).await.unwrap();
    let rev = recv(&mut ws, "snapshot").await["rev"].as_u64().unwrap();
    let op = json!({"op":"move","profile":"home","orientation":"landscape","id":"home/vol","pos":[0,1]});
    let msg = |v: Value| Message::Text(v.to_string().into());

    ws.send(msg(json!({"t":"edit","rev":rev,"op":op}))).await.unwrap();
    let r = recv(&mut ws, "edit_result").await;
    assert_eq!((r["ok"].as_bool(), r["can_undo"].as_bool()), (Some(true), Some(true)), "{r}");
    // The reply carries the new revision (the snapshot may come before or after it).
    let new_rev = r["rev"].as_u64().expect("rev on success");
    assert_eq!(new_rev, h.state.config.load().rev);
    assert!(new_rev > rev);
    // A second edit sent straight away with that revision is not stale.
    let op2 = json!({"op":"move","profile":"home","orientation":"landscape","id":"home/vol","pos":[1,1]});
    ws.send(msg(json!({"t":"edit","rev":new_rev,"op":op2}))).await.unwrap();
    let r = recv(&mut ws, "edit_result").await;
    assert_eq!(r["ok"].as_bool(), Some(true), "{r}");
    ws.send(msg(json!({"t":"undo"}))).await.unwrap();
    assert_eq!(recv(&mut ws, "edit_result").await["ok"].as_bool(), Some(true));

    ws.send(msg(json!({"t":"edit","rev":rev,"op":op}))).await.unwrap();
    let r = recv(&mut ws, "edit_result").await;
    assert_eq!((r["ok"].as_bool(), r["msg"].as_str()), (Some(false), Some(STALE)), "{r}");
    assert!(r.get("rev").is_none(), "no rev on failure: {r}");

    ws.send(msg(json!({"t":"undo"}))).await.unwrap();
    let r = recv(&mut ws, "edit_result").await;
    assert_eq!((r["ok"].as_bool(), r["can_undo"].as_bool()), (Some(true), Some(false)), "{r}");
}


#[tokio::test]
async fn snapshot_carries_can_undo_and_shared_pages() {
    let dir = tempfile::tempdir().unwrap();
    copy_dir(&fixture("basic"), dir.path());
    let h = tessel_host::server::spawn_test(dir.path()).await;
    let (_, token) = h.state.devices.add("Tab").unwrap();
    let url = format!("ws://{}/ws?token={token}", h.lan);
    let msg = |v: Value| Message::Text(v.to_string().into());
    let (mut ws, _) = tokio_tungstenite::connect_async(url.as_str()).await.unwrap();
    let s = recv(&mut ws, "snapshot").await;
    assert_eq!(s["can_undo"].as_bool(), Some(false), "{s}");
    assert!(s["pages"].as_array().unwrap().iter().all(|p| p["shared"] == true), "{s}");

    // Make a device copy of home, plus a page only this tablet has.
    let rev = s["rev"].as_u64().unwrap();
    ws.send(msg(json!({"t":"edit","rev":rev,"op":{"op":"fork_page","profile":"home"}}))).await.unwrap();
    let r = recv(&mut ws, "edit_result").await;
    assert_eq!(r["ok"].as_bool(), Some(true), "{r}");
    let rev = r["rev"].as_u64().unwrap();
    ws.send(msg(json!({"t":"edit","rev":rev,"op":{"op":"add_page","name":"Solo","device_only":true}}))).await.unwrap();
    assert_eq!(recv(&mut ws, "edit_result").await["ok"].as_bool(), Some(true));
    drop(ws);

    // A fresh connection (app restarted) learns at once that it can undo.
    let (mut ws, _) = tokio_tungstenite::connect_async(url.as_str()).await.unwrap();
    let s = recv(&mut ws, "snapshot").await;
    assert_eq!(s["can_undo"].as_bool(), Some(true), "{s}");
    let page = |k: &str| s["pages"].as_array().unwrap().iter().find(|p| p["key"] == k).cloned().unwrap();
    // The device copy of a shared page can go back to shared; the device-only page cannot.
    assert_eq!((page("home")["scope"].as_str(), page("home")["shared"].as_bool()), (Some("device"), Some(true)));
    assert_eq!((page("solo")["scope"].as_str(), page("solo")["shared"].as_bool()), (Some("device"), Some(false)));
    assert_eq!(page("media")["shared"].as_bool(), Some(true));
}

/// A widget written by the editor reads naturally by hand: `kind` comes first in the inline table.
#[test]
fn widget_table_writes_kind_first() {
    let e = Env::new("basic");
    e.edit(json!({"op":"update_tile","profile":"home","orientation":"landscape","id":"home/0,0",
        "patch":{"widget": {"seconds": false, "kind": "clock", "h24": true, "style": "dot_matrix"}}}))
        .unwrap();
    let text = e.read("profiles/home.toml");
    assert!(
        text.contains(r#"widget = { kind = "clock", h24 = true, seconds = false, style = "dot_matrix" }"#),
        "{text}"
    );
    // Same for a `[table]` the editor creates (a device wallpaper).
    e.edit(json!({"op":"set_wallpaper","scope":"device","profile":null,"orientation":null,
        "patch":{"image":"ab.jpg","kind":"image"}}))
        .unwrap();
    let text = e.read("tessel.toml");
    assert!(text.contains("kind = \"image\"
image = \"ab.jpg\""), "{text}");
}

#[test]
fn set_lyrics_writes_device_table_validates_and_undoes() {
    let e = Env::new("basic");
    let before = e.read("tessel.toml");
    e.edit(json!({"op":"set_lyrics","patch":{"style":"chat","background":"art"}})).unwrap();
    let cfg = e.cfg();
    let l = cfg.global.devices["Tab"].lyrics.as_ref().unwrap();
    assert_eq!((l.style, l.background, l.font), (Some(tessel_core::LyricStyle::Chat), Some(tessel_core::LyricBackground::Art), None));
    assert!(e.read("tessel.toml").contains("[devices.Tab.lyrics]\n"));
    // Strict: an unknown id or key is refused and nothing is written.
    let after = e.read("tessel.toml");
    assert!(e.edit(json!({"op":"set_lyrics","patch":{"style":"texting"}})).is_err());
    assert!(e.edit(json!({"op":"set_lyrics","patch":{"size":2}})).is_err());
    assert_eq!(e.read("tessel.toml"), after);
    // `null` clears a key.
    e.edit(json!({"op":"set_lyrics","patch":{"background":null,"glow":"none"}})).unwrap();
    let cfg = e.cfg();
    let l = cfg.global.devices["Tab"].lyrics.as_ref().unwrap();
    assert_eq!((l.background, l.glow), (None, Some(tessel_core::LyricGlow::None)));
    edit::undo(&e.st, &e.tab).unwrap();
    edit::undo(&e.st, &e.tab).unwrap();
    assert_eq!(e.read("tessel.toml"), before);
}
