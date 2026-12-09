//! Editor model: tile ids, portrait layouts, device-only pages, theme presets, wallpaper layers.
use std::fs;
use std::path::Path;
use tessel_core::config::*;
use tessel_core::*;

/// The shipped first-run `home.toml` (crates/tessel-host/src/defaults.rs).
const HOME: &str = r##"name = "Home"
grid = { cols = 5, rows = 3 }

[[tile]]
pos = [0, 0]
span = [2, 1]
widget = { kind = "flip_clock", seconds = false, h24 = true }

[[tile]]
pos = [2, 0]
span = [2, 1]
widget = "now_playing"

[[tile]]
pos = [4, 0]
widget = "volume"

[[tile]]
pos = [0, 1]
label = "Agents"
icon = "bot"
on.tap = { open_screen = "agents" }

[[tile]]
pos = [1, 1]
label = "Apps"
icon = "folder"
on.tap = { folder = "apps" }

[tile.folder]
id = "apps"
grid = { cols = 3, rows = 2 }

[[tile.folder.tile]]
pos = [0, 0]
label = "Back"
icon = "arrow-left"
on.tap = "back"

[[tile.folder.tile]]
pos = [1, 0]
label = "Notepad"
icon = "notebook"
on.tap = { launch = { path = "notepad.exe" } }

[[tile]]
pos = [2, 1]
label = "Coding"
icon = "code"
on.tap = { profile = "home" }

[[tile]]
pos = [4, 2]
label = "Shutdown"
icon = "power"
style = { bg = "#3a1212" }
on.hold = { power = "shutdown" }
"##;

const GLOBAL: &str = r##"[theme]
accent = "#7c5cff"
radius = 18
gap = 10
font = "Plus Jakarta Sans"

[devices.default]
start_profile = "home"
"##;

fn write(dir: &Path, rel: &str, text: &str) {
    let p = dir.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

fn load(files: &[(&str, &str)]) -> Result<Config, ConfigError> {
    let d = tempfile::tempdir().unwrap();
    for (rel, text) in files {
        write(d.path(), rel, text);
    }
    load_dir(d.path())
}

fn snap(cfg: &Config, device: &str, profile: &str) -> Snapshot {
    build_snapshot(cfg, &NavState::new(profile), device, 7, &[], 0)
}

fn page(body: &str) -> String {
    format!("name = \"P\"\ngrid = {{ cols = 3, rows = 2 }}\n{body}")
}

#[test]
fn old_profile_loads_unchanged() {
    let c = load(&[("tessel.toml", GLOBAL), ("profiles/home.toml", HOME)]).unwrap();
    let s = snap(&c, "", "home");
    let ids: Vec<&str> = s.tiles.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, ["home/0,0", "home/2,0", "home/4,0", "home/0,1", "home/1,1", "home/2,1", "home/4,2"]);
    assert_eq!(s.tiles[0].span, [2, 1]);
    assert!(s.tiles.iter().all(|t| t.key.is_none()));
    assert!(s.portrait.is_none());
    assert!(s.unplaced.landscape.is_empty() && s.unplaced.portrait.is_empty());
    assert_eq!(s.scope, Scope::Shared);
    assert_eq!(s.rev, 7);
    let mut n = NavState::new("home");
    n.apply(NavCmd::Folder("apps".into()), &c, "").unwrap();
    let s = build_snapshot(&c, &n, "", 0, &[], 0);
    assert_eq!(s.tiles[1].id, "home/apps/1,0");
    assert!(tile_by_id(&c, "", &n, "home/apps/1,0").is_some());
}

#[test]
fn all_tile_keys_cover_pages_and_folders() {
    let c = load(&[("tessel.toml", GLOBAL), ("profiles/home.toml", HOME)]).unwrap();
    let keys = layout::all_tile_keys(&c);
    for k in ["home/0,0", "home/1,1", "home/apps/0,0", "home/apps/1,0", "home/4,2"] {
        assert!(keys.contains(k), "{k} missing from {keys:?}");
    }
    assert!(!keys.contains("home/3,0"));
}

#[test]
fn tile_ids_use_id_when_set() {
    let body = "[[tile]]\nid = \"build\"\npos = [1, 0]\nlabel = \"Build\"\n[[tile]]\npos = [0, 0]\n";
    let c = load(&[("profiles/p.toml", &page(body))]).unwrap();
    let s = snap(&c, "", "p");
    assert_eq!(s.tiles[0].id, "p/build");
    assert_eq!(s.tiles[0].key.as_deref(), Some("build"));
    assert_eq!(s.tiles[1].id, "p/0,0");
    assert!(tile_by_id(&c, "", &NavState::new("p"), "p/build").is_some());
    let t = &c.profiles["p"].tiles[0];
    assert_eq!(tile_key(t, "p"), "p/build");
}

#[test]
fn portrait_placements_resolve() {
    let body = r#"
[portrait]
grid = { cols = 2, rows = 3 }
place = [{ id = "a", pos = [0, 2] }, { id = "b", pos = [0, 0], span = [2, 1] }]

[[tile]]
id = "a"
pos = [0, 0]
[[tile]]
id = "b"
pos = [1, 0]
[[tile]]
id = "c"
pos = [2, 0]
"#;
    let c = load(&[("profiles/p.toml", &page(body))]).unwrap();
    let s = snap(&c, "", "p");
    let p = s.portrait.as_ref().unwrap();
    assert_eq!(p.grid, Grid { cols: 2, rows: 3 });
    let a = p.tiles.iter().find(|t| t.id == "p/a").unwrap();
    assert_eq!((a.pos, a.span), ([0, 2], [1, 1]));
    let b = p.tiles.iter().find(|t| t.id == "p/b").unwrap();
    assert_eq!((b.pos, b.span), ([0, 0], [2, 1]));
    assert_eq!(s.unplaced.portrait.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["p/c"]);
    // landscape unchanged
    assert_eq!(s.tiles.len(), 3);
}

#[test]
fn folder_portrait_resolves() {
    let body = r#"
[[tile]]
pos = [0, 0]
on.tap = { folder = "f" }
folder = { id = "f", grid = { cols = 2, rows = 1 }, portrait = { grid = { cols = 1, rows = 2 }, place = [{ id = "x", pos = [0, 1] }] }, tile = [ { id = "x", pos = [1, 0] } ] }
"#;
    let c = load(&[("profiles/p.toml", &page(body))]).unwrap();
    let mut n = NavState::new("p");
    n.apply(NavCmd::Folder("f".into()), &c, "").unwrap();
    let s = build_snapshot(&c, &n, "", 0, &[], 0);
    let p = s.portrait.unwrap();
    assert_eq!(p.tiles[0].id, "p/f/x");
    assert_eq!(p.tiles[0].pos, [0, 1]);
}

#[test]
fn unplaced_tile_goes_to_tray() {
    let body = "[[tile]]\nid = \"a\"\nlabel = \"A\"\n[[tile]]\npos = [0, 0]\n[[tile]]\nlabel = \"No id\"\n";
    let c = load(&[("profiles/p.toml", &page(body))]).unwrap();
    let s = snap(&c, "", "p");
    assert_eq!(s.tiles.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["p/0,0"]);
    let un: Vec<&str> = s.unplaced.landscape.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(un, ["p/a", "p/#2"]);
    assert!(tile_by_id(&c, "", &NavState::new("p"), "p/#2").is_some());
}

#[test]
fn duplicate_ids_rejected() {
    let body = r#"
[[tile]]
id = "x"
pos = [0, 0]
[[tile]]
pos = [1, 0]
folder = { id = "f", grid = { cols = 1, rows = 1 }, tile = [ { id = "x", pos = [0, 0] } ] }
"#;
    let e = load(&[("profiles/p.toml", &page(body))]).unwrap_err();
    assert!(e.msg.contains("\"x\"") && e.msg.contains("more than once"), "{}", e.msg);
    assert!(e.file.ends_with("p.toml"));
}

#[test]
fn bad_id_chars_rejected() {
    for id in ["", "a/b", "1,0", "a#b"] {
        let e = load(&[("profiles/p.toml", &page(&format!("[[tile]]\nid = \"{id}\"\npos = [0, 0]\n")))]).unwrap_err();
        assert!(e.msg.contains("id"), "{id}: {}", e.msg);
    }
}

#[test]
fn placement_unknown_id_rejected() {
    let body = "[portrait]\ngrid = { cols = 2, rows = 2 }\nplace = [{ id = \"ghost\", pos = [0, 0] }]\n[[tile]]\nid = \"a\"\npos = [0, 0]\n";
    let e = load(&[("profiles/p.toml", &page(body))]).unwrap_err();
    assert!(e.msg.contains("ghost"), "{}", e.msg);
}

#[test]
fn placement_out_of_bounds_or_overlapping_rejected() {
    let tiles = "[[tile]]\nid = \"a\"\npos = [0, 0]\n[[tile]]\nid = \"b\"\npos = [1, 0]\n";
    let oob = format!("[portrait]\ngrid = {{ cols = 2, rows = 2 }}\nplace = [{{ id = \"a\", pos = [1, 1], span = [2, 1] }}]\n{tiles}");
    let e = load(&[("profiles/p.toml", &page(&oob))]).unwrap_err();
    assert!(e.msg.contains("portrait") && e.msg.contains("fit"), "{}", e.msg);
    let overlap = format!(
        "[portrait]\ngrid = {{ cols = 2, rows = 2 }}\nplace = [{{ id = \"a\", pos = [0, 0], span = [2, 1] }}, {{ id = \"b\", pos = [1, 0] }}]\n{tiles}"
    );
    let e = load(&[("profiles/p.toml", &page(&overlap))]).unwrap_err();
    assert!(e.msg.contains("overlaps"), "{}", e.msg);
    let twice = format!(
        "[portrait]\ngrid = {{ cols = 2, rows = 2 }}\nplace = [{{ id = \"a\", pos = [0, 0] }}, {{ id = \"a\", pos = [1, 1] }}]\n{tiles}"
    );
    let e = load(&[("profiles/p.toml", &page(&twice))]).unwrap_err();
    assert!(e.msg.contains("more than once"), "{}", e.msg);
}

#[test]
fn device_profile_overrides_shared() {
    let dev = "name = \"Tab Home\"\ngrid = { cols = 2, rows = 2 }\n";
    let only = "name = \"Only\"\ngrid = { cols = 1, rows = 1 }\n";
    let c = load(&[
        ("profiles/home.toml", HOME),
        ("devices/Tab/profiles/home.toml", dev),
        ("devices/Tab/profiles/only.toml", only),
    ])
    .unwrap();
    let (p, scope) = profile_for(&c, "Tab", "home").unwrap();
    assert_eq!((p.name.as_str(), scope), ("Tab Home", Scope::Device));
    let (p, scope) = profile_for(&c, "Other", "home").unwrap();
    assert_eq!((p.name.as_str(), scope), ("Home", Scope::Shared));
    assert!(profile_for(&c, "Other", "only").is_none());

    let s = snap(&c, "Tab", "home");
    assert_eq!((s.profile_name.as_str(), s.scope), ("Tab Home", Scope::Device));
    assert_eq!(s.device_name, "Tab");
    let pages: Vec<(&str, Scope)> = s.pages.iter().map(|p| (p.key.as_str(), p.scope)).collect();
    assert_eq!(pages, [("home", Scope::Device), ("only", Scope::Device)]);
    assert_eq!(snap(&c, "Other", "home").pages.len(), 1);

    // nav: the device-only page exists for Tab only
    let mut n = NavState::new("home");
    n.apply(NavCmd::Profile("only".into()), &c, "Tab").unwrap();
    assert!(NavState::new("home").apply(NavCmd::Profile("only".into()), &c, "Other").is_err());
    let mut n2 = NavState::new("only");
    n2.repair(&c, "Other", "home");
    assert_eq!(n2.profile, "home");
    n.repair(&c, "Tab", "home");
    assert_eq!(n.profile, "only");
    assert_eq!(serde_json::to_value(Scope::Device).unwrap(), "device");
}

#[test]
fn device_name_with_quotes_and_spaces() {
    let name = "Arpit's Tab A8";
    let global = r##"
[devices."Arpit's Tab A8"]
start_profile = "mine"
[devices."Arpit's Tab A8".theme]
accent = "#00ff00"
"##;
    let c = load(&[
        ("tessel.toml", global),
        ("profiles/home.toml", HOME),
        ("devices/Arpit's Tab A8/profiles/mine.toml", "name = \"Mine\"\ngrid = { cols = 1, rows = 1 }\n"),
    ])
    .unwrap();
    assert!(c.device_profiles[name].contains_key("mine"));
    assert_eq!(c.global.devices[name].start_profile.as_deref(), Some("mine"));
    let s = snap(&c, name, "mine");
    assert_eq!(s.profile_name, "Mine");
    assert_eq!(s.theme.accent, "#00ff00");
    assert_eq!(snap(&c, "Other", "home").theme.accent, "#7c5cff");
}

#[test]
fn device_folder_names_are_windows_safe_and_round_trip() {
    let name = "Tab: A8 <x>?.";
    let folder = device_dir_name(name);
    assert_eq!(folder, "Tab%3A A8 %3Cx%3E%3F%2E");
    assert_eq!(device_dir_name("Arpit's Tab A8"), "Arpit's Tab A8");
    assert_eq!(device_dir_name("50% "), "50%25%20");
    let c = load(&[
        ("profiles/home.toml", HOME),
        (&format!("devices/{folder}/profiles/mine.toml"), "name = \"Mine\"\ngrid = { cols = 1, rows = 1 }\n"),
        ("devices/50%25%20/profiles/x.toml", "name = \"X\"\ngrid = { cols = 1, rows = 1 }\n"),
    ])
    .unwrap();
    assert!(c.device_profiles[name].contains_key("mine"));
    assert!(c.device_profiles["50% "].contains_key("x"));
}

#[test]
fn start_profile_may_name_device_only_page() {
    // ...but only for that device
    let e = load(&[
        ("tessel.toml", "[devices.Other]\nstart_profile = \"mine\"\n"),
        ("profiles/home.toml", HOME),
        ("devices/Tab/profiles/mine.toml", "name = \"Mine\"\ngrid = { cols = 1, rows = 1 }\n"),
    ])
    .unwrap_err();
    assert!(e.msg.contains("mine"), "{}", e.msg);
}

#[test]
fn device_profile_errors_name_its_file() {
    let e = load(&[("devices/Tab/profiles/bad.toml", &page("[[tile]]\npos = [9, 9]\nlabel = \"Far\"\n"))]).unwrap_err();
    assert!(e.file.ends_with("bad.toml") && e.file.to_string_lossy().contains("Tab"), "{:?}", e.file);
}

#[test]
fn defaults_match_today() {
    let t = resolve_theme(&ThemeLayer::default(), None);
    assert_eq!(t.accent, "#7c5cff");
    assert_eq!((t.radius, t.gap, t.idle_minutes), (18, 10, 5));
    assert_eq!(t.font, "Plus Jakarta Sans");
    assert_eq!(t.tile_style, TileStyleKind::Glass);
    assert_eq!(t.accent_from, AccentFrom::Manual);
    assert!(t.labels);
    // client/src/styles/theme.css: --text #f3f3f6, --muted = --text at 58% alpha
    assert_eq!((t.text.as_str(), t.muted.as_str()), ("#f3f3f6", "#f3f3f694"));
    // and an empty config produces the same
    let c = load(&[("profiles/p.toml", &page(""))]).unwrap();
    assert_eq!(snap(&c, "", "p").theme, t);
}

#[test]
fn preset_then_explicit() {
    let g: ThemeLayer = toml::from_str("preset = \"synth\"\naccent = \"#ff0000\"").unwrap();
    let t = resolve_theme(&g, None);
    let synth = resolve_theme(&ThemeLayer { preset: Some("synth".into()), ..Default::default() }, None);
    assert_eq!(t.accent, "#ff0000");
    assert_ne!(synth.accent, "#ff0000");
    assert_eq!(Theme { accent: synth.accent.clone(), ..t }, synth);
}

#[test]
fn device_preset_beats_global_explicit() {
    let g: ThemeLayer = toml::from_str("accent = \"#ff0000\"").unwrap();
    let d: ThemeLayer = toml::from_str("preset = \"moss\"").unwrap();
    let t = resolve_theme(&g, Some(&d));
    assert_eq!(Some(t.accent), preset("moss").unwrap().accent);
}

#[test]
fn every_preset_is_complete() {
    for name in PRESETS {
        let p = preset(name).unwrap_or_else(|| panic!("{name}"));
        assert!(
            p.accent.is_some() && p.accent_from.is_some() && p.text.is_some() && p.muted.is_some()
                && p.radius.is_some() && p.gap.is_some()
                && p.font.is_some() && p.tile_style.is_some() && p.tile_opacity.is_some()
                && p.blur.is_some() && p.labels.is_some() && p.icon_scale.is_some()
                && p.idle_minutes.is_some() && p.preset.is_none(),
            "{name}"
        );
        assert!(preset_wallpaper(name).and_then(|w| w.kind).is_some(), "{name}");
    }
    assert_eq!(preset("ember").unwrap().accent.as_deref(), Some("#7c5cff"));
    assert_eq!(preset("mono").unwrap().tile_style, Some(TileStyleKind::Outline));
    assert!(preset("nope").is_none());
}

/// WCAG relative luminance of an opaque `#rrggbb` colour.
fn luminance(hex: &str) -> f64 {
    assert_eq!(hex.len(), 7, "opaque #rrggbb expected: {hex}");
    let ch = |i: usize| {
        let c = u8::from_str_radix(&hex[i..i + 2], 16).unwrap() as f64 / 255.0;
        if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * ch(1) + 0.7152 * ch(3) + 0.0722 * ch(5)
}

fn contrast(a: &str, b: &str) -> f64 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

#[test]
fn paper_has_dark_text() {
    let t = resolve_theme(&ThemeLayer { preset: Some("paper".into()), ..Default::default() }, None);
    let bg = preset_wallpaper("paper").unwrap().color.unwrap();
    assert!(luminance(&t.text) < luminance(&bg), "paper text must be darker than its background");
    for c in [&t.text, &t.muted] {
        assert!(contrast(c, &bg) >= 4.5, "{c} on {bg}: {:.2}", contrast(c, &bg));
    }
}

#[test]
fn unknown_preset_rejected() {
    let e = load(&[("tessel.toml", "[theme]\npreset = \"lava\"\n")]).unwrap_err();
    assert!(e.msg.contains("lava") && e.msg.contains("ember"), "{}", e.msg);
}

#[test]
fn wallpaper_most_specific_wins() {
    let global = r#"
[wallpaper]
kind = "live"
live = "aurora"
dim = 0.2

[devices.Tab.wallpaper.portrait]
kind = "image"
image = "a3f9.jpg"
"#;
    let page_wall = "[wallpaper]\nkind = \"color\"\ncolor = \"#101010\"\n";
    let c = load(&[
        ("tessel.toml", global),
        ("profiles/p.toml", &page("")),
        ("profiles/q.toml", &page(page_wall)),
    ])
    .unwrap();
    let s = snap(&c, "Tab", "p");
    assert_eq!((s.wallpaper.landscape.kind, s.wallpaper.landscape.live), (WallKind::Live, LiveKind::Aurora));
    assert_eq!(s.wallpaper.portrait.kind, WallKind::Image);
    assert_eq!(s.wallpaper.portrait.image.as_deref(), Some("a3f9.jpg"));
    assert_eq!(s.wallpaper.portrait.dim, 0.2); // untouched keys come from the less specific layer
    assert_eq!(snap(&c, "Other", "p").wallpaper.portrait.kind, WallKind::Live);
    let s = snap(&c, "Tab", "q");
    assert_eq!(s.wallpaper.landscape.kind, WallKind::Color);
    assert_eq!(s.wallpaper.portrait.kind, WallKind::Color);
    assert_eq!(s.wallpaper.portrait.color, "#101010");
}

#[test]
fn orientation_sub_table_beats_base_of_same_layer() {
    let l: WallpaperLayer = toml::from_str("kind = \"live\"\n[portrait]\nkind = \"album_art\"\n").unwrap();
    assert_eq!(resolve_wallpaper(&[&l], Orientation::Portrait).kind, WallKind::AlbumArt);
    assert_eq!(resolve_wallpaper(&[&l], Orientation::Landscape).kind, WallKind::Live);
    assert_eq!(resolve_wallpaper(&[], Orientation::Landscape).kind, WallKind::None);
}

#[test]
fn global_preset_supplies_default_wallpaper() {
    let c = load(&[("tessel.toml", "[theme]\npreset = \"midnight\"\n"), ("profiles/p.toml", &page(""))]).unwrap();
    let want = resolve_wallpaper(&[&preset_wallpaper("midnight").unwrap()], Orientation::Landscape);
    assert_eq!(snap(&c, "", "p").wallpaper.landscape, want);
    // an explicit global wallpaper beats the preset's
    let c = load(&[
        ("tessel.toml", "[theme]\npreset = \"midnight\"\n[wallpaper]\nkind = \"none\"\n"),
        ("profiles/p.toml", &page("")),
    ])
    .unwrap();
    assert_eq!(snap(&c, "", "p").wallpaper.landscape.kind, WallKind::None);
}

#[test]
fn device_preset_brings_its_wallpaper() {
    let global = "[wallpaper]
kind = \"live\"
live = \"aurora\"
[devices.Tab.theme]
preset = \"paper\"
";
    let c = load(&[("tessel.toml", global), ("profiles/p.toml", &page(""))]).unwrap();
    let paper = resolve_wallpaper(&[&preset_wallpaper("paper").unwrap()], Orientation::Landscape);
    let s = snap(&c, "Tab", "p");
    assert_eq!(s.wallpaper.landscape.kind, WallKind::Color);
    assert_eq!(s.wallpaper.landscape.color, paper.color);
    assert_eq!(s.wallpaper.portrait.color, paper.color);
    assert_eq!(s.theme.text, preset("paper").unwrap().text.unwrap());
    // other devices keep the global aurora
    let o = snap(&c, "Other", "p");
    assert_eq!((o.wallpaper.landscape.kind, o.wallpaper.landscape.live), (WallKind::Live, LiveKind::Aurora));
    // an explicit device wallpaper still beats the device preset's
    let c = load(&[
        ("tessel.toml", &format!("{global}[devices.Tab.wallpaper]
kind = \"none\"
")),
        ("profiles/p.toml", &page("")),
    ])
    .unwrap();
    assert_eq!(snap(&c, "Tab", "p").wallpaper.landscape.kind, WallKind::None);
}

#[test]
fn tile_style_new_keys_parse() {
    let body = "[[tile]]\npos = [0, 0]\nstyle = { image = \"ab.png\", glass = false, accent = \"#123456\" }\n";
    let c = load(&[("profiles/p.toml", &page(body))]).unwrap();
    let st = c.profiles["p"].tiles[0].style.clone().unwrap();
    assert_eq!((st.image.as_deref(), st.glass, st.accent.as_deref()), (Some("ab.png"), Some(false), Some("#123456")));
}

#[test]
fn snapshot_serialises_new_fields() {
    let c = load(&[("profiles/p.toml", &page("[[tile]]\nid = \"a\"\n"))]).unwrap();
    let v = serde_json::to_value(snap(&c, "Tab", "p")).unwrap();
    for k in ["theme", "portrait", "unplaced", "wallpaper", "scope", "pages", "rev", "device_name"] {
        assert!(v.get(k).is_some(), "{k}");
    }
    assert_eq!(v["theme"]["tile_style"], "glass");
    assert_eq!(v["theme"]["text"], "#f3f3f6");
    assert_eq!(v["wallpaper"]["portrait"]["kind"], "none");
    assert_eq!(v["unplaced"]["landscape"][0]["key"], "a");
}

#[test]
fn snapshot_carries_tile_actions_in_toml_shape() {
    let body = "[[tile]]
id = \"a\"
pos = [0, 0]
on.tap = { hotkey = \"ctrl+shift+b\" }
on.long = \"back\"
                on.hold = { power = \"shutdown\" }
on.double = { launch = { path = \"C:/x.exe\" } }
";
    let c = load(&[("profiles/p.toml", &page(body))]).unwrap();
    let v = serde_json::to_value(snap(&c, "Tab", "p")).unwrap();
    let t = &v["tiles"][0];
    assert_eq!(t["on"]["tap"], serde_json::json!({ "hotkey": "ctrl+shift+b" }));
    assert_eq!(t["on"]["long"], "back");
    assert_eq!(t["on"]["hold"], serde_json::json!({ "power": "shutdown" }));
    assert_eq!(t["on"]["double"], serde_json::json!({ "launch": { "path": "C:/x.exe", "args": [] } }));
    assert_eq!(t["folder"], false);
    let none = load(&[("profiles/p.toml", &page("[[tile]]
pos = [0, 0]
"))]).unwrap();
    let v = serde_json::to_value(snap(&none, "Tab", "p")).unwrap();
    assert_eq!(v["tiles"][0]["on"], serde_json::json!({}));
}

#[test]
fn schema_documents_new_keys() {
    let s = json_schema();
    for k in ["portrait", "Placement", "wallpaper", "aurora"] {
        assert!(s.contains(k), "{k}");
    }
    let g = global_json_schema();
    for k in ["preset", "midnight", "tile_style"] {
        assert!(g.contains(k), "{k}");
    }
}

#[test]
fn snapshot_lists_keys_this_device_and_page_override() {
    let global = r##"
[devices.Tab.theme]
radius = 4
accent = "#ff0000"

[devices.Tab.wallpaper]
dim = 0.5

[devices.Tab.wallpaper.portrait]
kind = "image"
image = "a.jpg"

[devices.Pre.theme]
preset = "moss"
"##;
    let page_wall = "[wallpaper]\ncolor = \"#101010\"\n[wallpaper.landscape]\nblur = 3\n";
    let c = load(&[("tessel.toml", global), ("profiles/p.toml", &page(page_wall))]).unwrap();
    let o = snap(&c, "Tab", "p").overrides;
    assert_eq!(o.theme, ["accent", "radius"]);
    assert_eq!(o.device_wallpaper.landscape, ["dim"]);
    assert_eq!(o.device_wallpaper.portrait, ["dim", "image", "kind"]);
    assert_eq!(o.page_wallpaper.landscape, ["blur", "color"]);
    assert_eq!(o.page_wallpaper.portrait, ["color"]);
    // A device preset overrides every theme key, and brings its wallpaper keys.
    let o = snap(&c, "Pre", "p").overrides;
    assert!(o.theme.len() == 13 && o.theme.contains(&"font".to_string()));
    assert!(o.device_wallpaper.landscape.contains(&"kind".to_string()));
    // A device without its own tables overrides nothing.
    assert!(snap(&c, "Other", "p").overrides.theme.is_empty());
}

/// The four looks from the owner's references: each loads by name, uses its card style and
/// wallpaper, and keeps text and muted text at >= 4.5:1 where they're drawn.
#[test]
fn reference_looks_load_and_resolve() {
    let want = [
        ("ink", TileStyleKind::Ink, LiveKind::Sparkle),
        ("candy", TileStyleKind::Candy, LiveKind::Aurora),
        ("arcade", TileStyleKind::Glow, LiveKind::Aurora),
        ("blob", TileStyleKind::Ink, LiveKind::Drip),
        ("grimoire", TileStyleKind::Glow, LiveKind::Sparkle),
    ];
    for (name, style, live) in want {
        assert!(PRESETS.contains(&name), "{name}");
        let c = load(&[("tessel.toml", &format!("[theme]\npreset = \"{name}\"\n")), ("profiles/p.toml", &page(""))])
            .unwrap_or_else(|e| panic!("{name}: {}", e.msg));
        let s = snap(&c, "", "p");
        assert_eq!(s.theme.tile_style, style, "{name}");
        let w = preset_wallpaper(name).unwrap();
        if w.kind == Some(WallKind::Live) {
            assert_eq!(w.live, Some(live), "{name}");
        }
    }
}

#[test]
fn reference_looks_text_contrast() {
    // Where the deck's own text (top bar, page names) sits on bare wallpaper.
    let backdrops: [(&str, Vec<String>); 5] = [
        ("grimoire", vec![preset_wallpaper("grimoire").unwrap().color.unwrap()]),
        ("ink", vec![preset_wallpaper("ink").unwrap().color.unwrap()]),
        ("candy", preset_wallpaper("candy").unwrap().gradient.unwrap()),
        ("arcade", preset_wallpaper("arcade").unwrap().gradient.unwrap()),
        // Blob's top bar sits on the cream band the drips hang from (the first gradient stop).
        ("blob", vec![preset_wallpaper("blob").unwrap().gradient.unwrap()[0].clone()]),
    ];
    for (name, bgs) in backdrops {
        let t = resolve_theme(&ThemeLayer { preset: Some(name.into()), ..Default::default() }, None);
        for bg in &bgs {
            let muted = flatten(&t.muted, bg);
            for c in [&t.text, &muted] {
                assert!(contrast(c, bg) >= 4.5, "{name}: {c} on {bg}: {:.2}", contrast(c, bg));
            }
        }
    }
}

/// `#rrggbb` or `#rrggbbaa` composited over an opaque `bg`.
fn flatten(c: &str, bg: &str) -> String {
    if c.len() == 7 {
        return c.into();
    }
    let a = u8::from_str_radix(&c[7..9], 16).unwrap() as f64 / 255.0;
    let ch = |s: &str, i: usize| u8::from_str_radix(&s[i..i + 2], 16).unwrap() as f64;
    let mix = |i: usize| (ch(bg, i) + (ch(c, i) - ch(bg, i)) * a).round() as u8;
    format!("#{:02x}{:02x}{:02x}", mix(1), mix(3), mix(5))
}

#[test]
fn new_card_styles_and_live_kinds_parse() {
    for (s, k) in [("ink", TileStyleKind::Ink), ("candy", TileStyleKind::Candy), ("glow", TileStyleKind::Glow)] {
        let l: ThemeLayer = toml::from_str(&format!("tile_style = \"{s}\"")).unwrap();
        assert_eq!(l.tile_style, Some(k));
    }
    for (s, k) in [("drip", LiveKind::Drip), ("sparkle", LiveKind::Sparkle)] {
        let l: WallpaperLayer = toml::from_str(&format!("kind = \"live\"\nlive = \"{s}\"")).unwrap();
        assert_eq!(l.live, Some(k));
    }
    let g = global_json_schema();
    for k in ["ink", "candy", "arcade", "blob", "glow", "drip", "sparkle"] {
        assert!(g.contains(k), "schema lacks {k}");
    }
}
