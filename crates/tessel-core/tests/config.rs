use std::fs;
use std::path::Path;
use tessel_core::config::{json_schema, load_dir, Action, ClockStyle, TimerMode, VisColor, VisStyle, WidgetKind};

const GLOBAL: &str = r##"
[theme]
accent = "#7c5cff"
radius = 18
gap = 10
font = "Plus Jakarta Sans"

[devices.default]
start_profile = "home"

[[context]]
app = "Code.exe"
profile = "coding"
"##;

const CODING: &str = r##"
name = "Coding"
grid = { cols = 5, rows = 3 }

[[tile]]
pos = [0, 0]
label = "Build"
icon = "hammer"
on.tap = { hotkey = "ctrl+shift+b" }

[[tile]]
pos = [1, 0]
span = [2, 1]
label = "Agents"
icon = "bot"
on.tap = { open_screen = "agents" }

[[tile]]
pos = [4, 2]
label = "Shutdown"
icon = "power"
style = { bg = "#3a1212" }
on.hold = { power = "shutdown" }
"##;

fn write(dir: &Path, global: &str, profiles: &[(&str, &str)]) {
    fs::write(dir.join("tessel.toml"), global).unwrap();
    fs::create_dir_all(dir.join("profiles")).unwrap();
    for (n, c) in profiles {
        fs::write(dir.join("profiles").join(format!("{n}.toml")), c).unwrap();
    }
}

fn profile(body: &str) -> String {
    format!("name = \"P\"\ngrid = {{ cols = 3, rows = 2 }}\n{body}")
}

fn load_err(body: &str) -> tessel_core::ConfigError {
    let d = tempfile::tempdir().unwrap();
    write(d.path(), "", &[("p", &profile(body))]);
    load_dir(d.path()).unwrap_err()
}

#[test]
fn parses_spec_example() {
    let d = tempfile::tempdir().unwrap();
    write(d.path(), GLOBAL, &[("coding", CODING), ("home", &profile(""))]);
    let c = load_dir(d.path()).unwrap();
    assert_eq!(c.global.theme.accent.as_deref(), Some("#7c5cff"));
    assert_eq!(c.global.theme.idle_minutes, None);
    assert_eq!(c.global.devices["default"].start_profile.as_deref(), Some("home"));
    assert_eq!(c.global.context[0].app, "Code.exe");
    let p = &c.profiles["coding"];
    assert_eq!(p.tiles.len(), 3);
    assert_eq!(p.tiles[1].span, [2, 1]);
    assert_eq!(p.tiles[0].span, [1, 1]);
    assert_eq!(p.tiles[0].on.tap, Some(Action::Hotkey("ctrl+shift+b".into())));
    assert_eq!(p.tiles[0].pos, Some([0, 0]));
}

#[test]
fn overlap_is_error() {
    let e = load_err(
        "[[tile]]\npos=[0,0]\nspan=[2,1]\nlabel=\"Alpha\"\n[[tile]]\npos=[1,0]\nlabel=\"Beta\"\n",
    );
    assert!(e.msg.contains("Alpha") && e.msg.contains("Beta"), "{}", e.msg);
}

#[test]
fn out_of_grid_is_error() {
    let e = load_err("[[tile]]\npos=[2,1]\nspan=[2,1]\nlabel=\"Wide\"\n");
    assert!(e.msg.contains("Wide"), "{}", e.msg);
}

#[test]
fn shutdown_on_tap_is_error() {
    let e = load_err("[[tile]]\npos=[0,0]\nlabel=\"Off\"\non.tap = { power = \"shutdown\" }\n");
    assert!(e.msg.contains("hold"), "{}", e.msg);
    // lock on tap is fine
    let d = tempfile::tempdir().unwrap();
    write(
        d.path(),
        "",
        &[("p", &profile("[[tile]]\npos=[0,0]\non.tap = { power = \"lock\" }\n"))],
    );
    load_dir(d.path()).unwrap();
}

#[test]
fn bad_toml_reports_line() {
    let d = tempfile::tempdir().unwrap();
    write(d.path(), "", &[("p", "name = \"P\"\ngrid = { cols = 3, rows = 2 }\nthis is bad\n")]);
    let e = load_dir(d.path()).unwrap_err();
    assert_eq!(e.line, Some(3));
    assert!(e.file.ends_with("p.toml"));
}

#[test]
fn schema_mentions_tile() {
    assert!(json_schema().contains("Tile"));
}

#[test]
fn widgets_and_folders_parse() {
    let d = tempfile::tempdir().unwrap();
    let body = r#"
[[tile]]
pos = [0, 0]
widget = { kind = "visualizer", style = "radial" }
[[tile]]
pos = [1, 0]
widget = "now_playing"
[[tile]]
pos = [2, 0]
widget = { kind = "gauge", metric = "cpu" }
[[tile]]
pos = [0, 1]
label = "Tools"
on.tap = { folder = "tools" }
folder = { id = "tools", grid = { cols = 2, rows = 1 }, tile = [ { pos = [0, 0], on = { tap = "back" } } ] }
"#;
    write(d.path(), "", &[("p", &profile(body))]);
    let c = load_dir(d.path()).unwrap();
    let t = &c.profiles["p"].tiles;
    assert!(matches!(t[0].widget, Some(WidgetKind::Visualizer { .. })));
    assert_eq!(t[1].widget, Some(WidgetKind::NowPlaying));
    assert_eq!(t[3].folder.as_ref().unwrap().tiles[0].on.tap, Some(Action::Back));
}

#[test]
fn flip_clock_alias_loads() {
    let d = tempfile::tempdir().unwrap();
    let body = r#"
[[tile]]
pos = [0, 0]
widget = { kind = "flip_clock", seconds = true, h24 = false }
[[tile]]
pos = [1, 0]
widget = "flip_clock"
[[tile]]
pos = [2, 0]
widget = { kind = "flip_clock" }
"#;
    write(d.path(), "", &[("p", &profile(body))]);
    let c = load_dir(d.path()).unwrap();
    let t = &c.profiles["p"].tiles;
    assert_eq!(t[0].widget, Some(WidgetKind::Clock { style: ClockStyle::Flip, seconds: true, h24: false, date: false }));
    let flip = Some(WidgetKind::Clock { style: ClockStyle::Flip, seconds: false, h24: true, date: false });
    assert_eq!(t[1].widget, flip);
    assert_eq!(t[2].widget, flip);
    // Unknown keys stay errors under the old name too.
    let e = load_err("[[tile]]\npos=[0,0]\nwidget = { kind = \"flip_clock\", sparkle = true }\n");
    assert!(e.msg.contains("sparkle"), "{}", e.msg);
}

#[test]
fn clock_default_is_dot_matrix() {
    let d = tempfile::tempdir().unwrap();
    let body = r#"
[[tile]]
pos = [0, 0]
widget = "clock"
[[tile]]
pos = [1, 0]
widget = { kind = "clock", date = true }
[[tile]]
pos = [2, 0]
widget = { kind = "clock", style = "flip", seconds = true }
[[tile]]
pos = [0, 1]
widget = { kind = "timer", minutes = 5 }
[[tile]]
pos = [1, 1]
widget = { kind = "timer", minutes = 0, mode = "stopwatch" }
"#;
    write(d.path(), "", &[("p", &profile(body))]);
    let c = load_dir(d.path()).unwrap();
    let t = &c.profiles["p"].tiles;
    assert_eq!(t[0].widget, Some(WidgetKind::Clock { style: ClockStyle::DotMatrix, seconds: false, h24: true, date: false }));
    assert_eq!(t[1].widget, Some(WidgetKind::Clock { style: ClockStyle::DotMatrix, seconds: false, h24: true, date: true }));
    assert_eq!(t[2].widget, Some(WidgetKind::Clock { style: ClockStyle::Flip, seconds: true, h24: true, date: false }));
    assert_eq!(t[3].widget, Some(WidgetKind::Timer { minutes: 5, mode: TimerMode::Countdown }));
    assert_eq!(t[4].widget, Some(WidgetKind::Timer { minutes: 0, mode: TimerMode::Stopwatch }));
    // The snapshot (and so the client) sees the new name and every field.
    let json = serde_json::to_value(&t[0].widget).unwrap();
    assert_eq!(json, serde_json::json!({ "kind": "clock", "style": "dot_matrix", "seconds": false, "h24": true, "date": false }));
    let json = serde_json::to_value(&t[3].widget).unwrap();
    assert_eq!(json, serde_json::json!({ "kind": "timer", "minutes": 5, "mode": "countdown" }));
}

#[test]
fn bad_global_toml_reports_file_and_line() {
    let d = tempfile::tempdir().unwrap();
    write(d.path(), "[theme]\naccent = \"#fff\"\nradius = = 3\n", &[]);
    let e = load_dir(d.path()).unwrap_err();
    assert!(e.file.ends_with("tessel.toml"));
    assert_eq!(e.line, Some(3));
}

#[test]
fn validation_failure_names_profile_file() {
    let e = load_err("[[tile]]\npos=[5,5]\nlabel=\"Far\"\n");
    assert!(e.file.ends_with("p.toml"));
    assert_eq!(e.line, None);
    assert!(e.msg.contains("Far"));
}

#[test]
fn restart_shutdown_rejected_on_long_and_double() {
    for trig in ["long", "double"] {
        for cmd in ["shutdown", "restart"] {
            let e = load_err(&format!(
                "[[tile]]\npos=[0,0]\nlabel=\"X\"\non.{trig} = {{ power = \"{cmd}\" }}\n"
            ));
            assert!(e.msg.contains(trig) && e.msg.contains("hold"), "{}", e.msg);
        }
    }
    // hold is valid for both
    let d = tempfile::tempdir().unwrap();
    write(d.path(), "", &[("p", &profile("[[tile]]\npos=[0,0]\non.hold = { power = \"restart\" }\n"))]);
    load_dir(d.path()).unwrap();
}

#[test]
fn unknown_key_is_error() {
    let e = load_err("[[tile]]\npos=[0,0]\nlabl=\"typo\"\n");
    assert!(e.msg.contains("labl"), "{}", e.msg);
    let d = tempfile::tempdir().unwrap();
    write(d.path(), "[theme]\naccnt = \"#fff\"\n", &[]);
    assert!(load_dir(d.path()).unwrap_err().msg.contains("accnt"));
}

#[test]
fn malformed_widget_names_cause() {
    let e = load_err("[[tile]]\npos=[0,0]\nwidget = { kind = \"nope\" }\n");
    assert!(e.msg.contains("nope"), "{}", e.msg);
    assert!(!e.msg.contains("untagged"), "{}", e.msg);
    let e = load_err("[[tile]]\npos=[0,0]\nwidget = { kind = \"gauge\" }\n");
    assert!(e.msg.contains("metric"), "{}", e.msg);
    let e = load_err("[[tile]]\npos=[0,0]\nwidget = \"bogus\"\n");
    assert!(e.msg.contains("bogus"), "{}", e.msg);
}

#[test]
fn context_rule_to_missing_profile_is_error() {
    let d = tempfile::tempdir().unwrap();
    write(d.path(), "[[context]]\napp = \"Code.exe\"\nprofile = \"nope\"\n", &[("p", &profile(""))]);
    let e = load_dir(d.path()).unwrap_err();
    assert!(e.file.ends_with("tessel.toml"));
    assert!(e.msg.contains("nope"), "{}", e.msg);
}

#[test]
fn start_profile_missing_is_error() {
    let d = tempfile::tempdir().unwrap();
    write(d.path(), "[devices.default]\nstart_profile = \"ghost\"\n", &[("p", &profile(""))]);
    let e = load_dir(d.path()).unwrap_err();
    assert!(e.file.ends_with("tessel.toml"));
    assert!(e.msg.contains("ghost"), "{}", e.msg);
}

#[test]
fn rules_naming_existing_profiles_are_fine() {
    let d = tempfile::tempdir().unwrap();
    write(
        d.path(),
        "[devices.default]\nstart_profile = \"p\"\n[[context]]\napp = \"a.exe\"\nprofile = \"p\"\n",
        &[("p", &profile(""))],
    );
    load_dir(d.path()).unwrap();
}

#[test]
fn lyrics_widget_parses_both_forms() {
    let d = tempfile::tempdir().unwrap();
    let body = "[[tile]]\npos = [0, 0]\nwidget = \"lyrics\"\n[[tile]]\npos = [1, 0]\nwidget = { kind = \"lyrics\" }\n";
    write(d.path(), "", &[("p", &profile(body))]);
    let c = load_dir(d.path()).unwrap();
    assert_eq!(c.profiles["p"].tiles[0].widget, Some(WidgetKind::Lyrics {}));
    assert_eq!(c.profiles["p"].tiles[1].widget, Some(WidgetKind::Lyrics {}));
    let e = load_err("[[tile]]\npos=[0,0]\nwidget = { kind = \"lyrics\", style = \"chat\" }\n");
    assert!(e.msg.contains("style"), "{}", e.msg);
}

#[test]
fn device_lyrics_look_loads_and_rejects_unknown() {
    let d = tempfile::tempdir().unwrap();
    write(
        d.path(),
        "[devices.Tab.lyrics]\nstyle = \"chat\"\nfont = \"serif\"\nbackground = \"art\"\nglow = \"orbit\"\n",
        &[("p", &profile(""))],
    );
    let c = load_dir(d.path()).unwrap();
    let look = tessel_core::resolve_lyrics(c.global.devices["Tab"].lyrics.as_ref());
    assert_eq!(look.style, tessel_core::LyricStyle::Chat);
    assert_eq!(look.glow, tessel_core::LyricGlow::Orbit);
    write(d.path(), "[devices.Tab.lyrics]\nsize = 3\n", &[("p", &profile(""))]);
    assert!(load_dir(d.path()).unwrap_err().msg.contains("size"));
    write(d.path(), "[devices.Tab.lyrics]\nstyle = \"nope\"\n", &[("p", &profile(""))]);
    assert!(load_dir(d.path()).unwrap_err().msg.contains("nope"));
}

#[test]
fn album_look_wallpaper_key_loads() {
    let d = tempfile::tempdir().unwrap();
    write(d.path(), "[wallpaper]\nkind = \"album_art\"\nalbum_look = \"grain\"\n", &[("p", &profile(""))]);
    let c = load_dir(d.path()).unwrap();
    assert_eq!(c.global.wallpaper.unwrap().album_look, Some(tessel_core::AlbumLook::Grain));
    write(d.path(), "[wallpaper]\nalbum_look = \"blurry\"\n", &[("p", &profile(""))]);
    assert!(load_dir(d.path()).unwrap_err().msg.contains("blurry"));
}

const VIS_STYLES: [(&str, VisStyle); 10] = [
    ("bars", VisStyle::Bars),
    ("mirror", VisStyle::Mirror),
    ("radial", VisStyle::Radial),
    ("wave", VisStyle::Wave),
    ("ring", VisStyle::Ring),
    ("led", VisStyle::Led),
    ("peaks", VisStyle::Peaks),
    ("orb", VisStyle::Orb),
    ("particles", VisStyle::Particles),
    ("terrain", VisStyle::Terrain),
];

#[test]
fn every_visualizer_style_loads_and_round_trips() {
    let d = tempfile::tempdir().unwrap();
    let body: String = VIS_STYLES
        .iter()
        .enumerate()
        .map(|(i, (n, _))| format!("[[tile]]
pos = [{}, {}]
widget = {{ kind = \"visualizer\", style = \"{n}\" }}
", i % 5, i / 5))
        .collect();
    write(d.path(), "", &[("p", &format!("name = \"P\"
grid = {{ cols = 5, rows = 2 }}
{body}"))]);
    let c = load_dir(d.path()).unwrap();
    let t = &c.profiles["p"].tiles;
    for (i, (name, style)) in VIS_STYLES.iter().enumerate() {
        let w = t[i].widget.clone().unwrap();
        assert_eq!(w, WidgetKind::Visualizer { style: *style, color: VisColor::Accent, caps: true });
        // JSON (the snapshot the client reads) and back.
        let json = serde_json::to_value(&w).unwrap();
        assert_eq!(json, serde_json::json!({ "kind": "visualizer", "style": name, "color": "accent", "caps": true }));
        assert_eq!(serde_json::from_value::<WidgetKind>(json).unwrap(), w);
        // TOML (what the editor writes) and back.
        let toml_text = toml::to_string(&w).unwrap();
        assert_eq!(toml::from_str::<WidgetKind>(&toml_text).unwrap(), w);
    }
}

#[test]
fn visualizer_color_and_caps_options() {
    let d = tempfile::tempdir().unwrap();
    let body = r#"
[[tile]]
pos = [0, 0]
widget = { kind = "visualizer", style = "bars", caps = false }
[[tile]]
pos = [1, 0]
widget = { kind = "visualizer", style = "wave", color = "rainbow" }
[[tile]]
pos = [2, 0]
widget = { kind = "visualizer", color = "palette" }
[[tile]]
pos = [0, 1]
widget = "visualizer"
"#;
    write(d.path(), "", &[("p", &profile(body))]);
    let c = load_dir(d.path()).unwrap();
    let t = &c.profiles["p"].tiles;
    assert_eq!(t[0].widget, Some(WidgetKind::Visualizer { style: VisStyle::Bars, color: VisColor::Accent, caps: false }));
    assert_eq!(t[1].widget, Some(WidgetKind::Visualizer { style: VisStyle::Wave, color: VisColor::Rainbow, caps: true }));
    assert_eq!(t[2].widget, Some(WidgetKind::Visualizer { style: VisStyle::Bars, color: VisColor::Palette, caps: true }));
    assert_eq!(t[3].widget, Some(WidgetKind::Visualizer { style: VisStyle::Bars, color: VisColor::Accent, caps: true }));
}

#[test]
fn unknown_visualizer_style_or_color_is_rejected() {
    let e = load_err("[[tile]]
pos=[0,0]
widget = { kind = \"visualizer\", style = \"lasers\" }
");
    assert!(e.msg.contains("lasers"), "{}", e.msg);
    let e = load_err("[[tile]]
pos=[0,0]
widget = { kind = \"visualizer\", color = \"plaid\" }
");
    assert!(e.msg.contains("plaid"), "{}", e.msg);
    let e = load_err("[[tile]]
pos=[0,0]
widget = { kind = \"visualizer\", glow = true }
");
    assert!(e.msg.contains("glow"), "{}", e.msg);
}

#[test]
fn schema_lists_every_visualizer_style_and_color() {
    let s = json_schema();
    for (name, _) in VIS_STYLES {
        assert!(s.contains(&format!("\"{name}\"")), "schema lacks {name}");
    }
    for c in ["accent", "rainbow", "palette"] {
        assert!(s.contains(&format!("\"{c}\"")), "schema lacks {c}");
    }
    assert!(s.contains("\"caps\""));
}

#[test]
fn kill_active_must_be_held() {
    let e = load_err("[[tile]]\npos=[0,0]\nlabel=\"Close\"\non.tap = \"kill_active\"\n");
    assert!(e.msg.contains("hold"), "{}", e.msg);
    let d = tempfile::tempdir().unwrap();
    write(d.path(), "", &[("p", &profile("[[tile]]\npos=[0,0]\nlabel=\"Close\"\non.hold = \"kill_active\"\n"))]);
    assert_eq!(load_dir(d.path()).unwrap().profiles["p"].tiles[0].on.hold, Some(Action::KillActive));
}

#[test]
fn life_weeks_widget_parses_and_checks_the_birth_date() {
    use tessel_core::config::WidgetKind;
    let d = tempfile::tempdir().unwrap();
    write(d.path(), "", &[("p", &profile("[[tile]]\npos=[0,0]\nwidget = { kind = \"life_weeks\", birth = \"2000-02-29\" }\n"))]);
    assert_eq!(
        load_dir(d.path()).unwrap().profiles["p"].tiles[0].widget,
        Some(WidgetKind::LifeWeeks { birth: "2000-02-29".into(), years: 90 })
    );
    for bad in ["2001-02-29", "2000-13-01", "20000101", "2000-1-01"] {
        let e = load_err(&format!("[[tile]]\npos=[0,0]\nwidget = {{ kind = \"life_weeks\", birth = \"{bad}\" }}\n"));
        assert!(e.msg.contains("birth"), "{bad}: {}", e.msg);
    }
    let e = load_err("[[tile]]\npos=[0,0]\nwidget = { kind = \"life_weeks\", birth = \"2000-01-01\", years = 0 }\n");
    assert!(e.msg.contains("years"), "{}", e.msg);
}
