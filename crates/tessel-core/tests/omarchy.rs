//! Omarchy themes: palette parsing (colors.toml, alacritty.toml), the palette → look mapping and
//! its contrast guarantees, bundled presets, imported theme files in the config dir.
use tessel_core::color::{contrast, is_light};
use tessel_core::config::{TileStyleKind, WallKind};
use tessel_core::omarchy::{builtins, look, surfaces, ImportedTheme, Palette, BUILTINS, MIN_CONTRAST};
use tessel_core::{global_json_schema, load_dir, preset, preset_wallpaper, resolve_wallpaper, Orientation, ThemeLayer, WallpaperLayer};

const TOKYO: &str = include_str!("fixtures/omarchy/tokyo-night-colors.toml");
const SEQUOIA: &str = include_str!("fixtures/omarchy/sequoia-light-colors.toml");
const OSAKA: &str = include_str!("fixtures/omarchy/osaka-jade-alacritty.toml");

/// Text and muted text read on every wallpaper stop and on a card over each.
fn assert_reads(name: &str, t: &ThemeLayer, w: &WallpaperLayer, light: bool) {
    let text = t.text.as_deref().unwrap();
    let muted = t.muted.as_deref().unwrap();
    assert_eq!(text.len(), 7, "{name}: opaque text");
    assert_eq!(muted.len(), 7, "{name}: opaque muted");
    for s in surfaces(w.gradient.as_ref().unwrap(), light, t.tile_opacity.unwrap()) {
        for c in [text, muted] {
            assert!(contrast(c, &s) >= MIN_CONTRAST, "{name}: {c} on {s}: {:.2}", contrast(c, &s));
        }
    }
    // The client picks its light/dark scheme from the text colour.
    assert_eq!(is_light(text), !light, "{name}: scheme from text {text}");
}

#[test]
fn tokyo_night_maps_to_a_dark_look() {
    let p = Palette::from_colors_toml(TOKYO).unwrap();
    assert!(!p.is_light());
    let (t, w) = look(&p, None);
    assert_eq!(t.accent.as_deref(), Some("#7aa2f7"));
    assert_eq!(t.font.as_deref(), Some("JetBrains Mono"));
    assert_eq!(t.tile_style, Some(TileStyleKind::Glass));
    assert_eq!(w.kind, Some(WallKind::Gradient));
    assert_eq!(w.color.as_deref(), Some("#1a1b26"));
    // darker_background → background → accent glow.
    let g = w.gradient.clone().unwrap();
    assert_eq!(&g[..2], ["#0e0e14", "#1a1b26"]);
    assert_eq!(w.image, None);
    assert_reads("tokyo-night", &t, &w, false);
    // Every theme key is set (a preset applies fully).
    let v = serde_json::to_value(&t).unwrap();
    for (k, val) in v.as_object().unwrap() {
        assert!(k == "preset" || !val.is_null(), "{k} unset");
    }
}

#[test]
fn light_theme_gets_dark_text_and_a_light_wallpaper() {
    let p = Palette::from_colors_toml(SEQUOIA).unwrap();
    assert!(p.is_light());
    let (t, w) = look(&p, None);
    assert_eq!(t.accent.as_deref(), Some("#007aff"));
    assert!(!is_light(t.text.as_deref().unwrap()));
    assert_eq!(w.gradient.as_ref().unwrap()[0], "#ececec");
    assert_eq!(w.dim, Some(0.0));
    assert_reads("sequoia-light", &t, &w, true);
}

#[test]
fn alacritty_only_theme_falls_back_to_its_terminal_colours() {
    let p = Palette::from_alacritty_toml(OSAKA).unwrap();
    assert_eq!(p.colors.get("background").map(String::as_str), Some("#111c18"));
    assert_eq!(p.colors.get("foreground").map(String::as_str), Some("#c1c497"));
    assert_eq!(p.colors.get("bright_white").map(String::as_str), Some("#9eebb3"));
    assert_eq!(p.colors.get("color8").map(String::as_str), Some("#53685b"));
    assert!(!p.is_light(), "mode comes from the dark background");
    let (t, w) = look(&p, Some("ab.jpg"));
    // No accent key: the normal blue stands in.
    assert_eq!(t.accent.as_deref(), Some("#509475"));
    assert_eq!(w.kind, Some(WallKind::Image));
    assert_eq!(w.image.as_deref(), Some("ab.jpg"));
    assert!(w.dim.unwrap() > 0.0, "dark photos are dimmed a little");
    assert_reads("osaka-jade", &t, &w, false);
}

#[test]
fn alacritty_hex_forms_and_errors() {
    let p = Palette::from_alacritty_toml("[colors.primary]\nbackground = '0xFDF6E3'\nforeground = '#586e75'\n").unwrap();
    assert!(p.is_light());
    assert_eq!(p.colors["background"], "#fdf6e3");
    let (t, w) = look(&p, None);
    assert_reads("solarized-ish", &t, &w, true);
    assert!(Palette::from_alacritty_toml("[font]\nsize = 11\n").unwrap_err().contains("[colors]"));
    assert!(Palette::from_alacritty_toml("[colors.cursor]\ncursor = '#ffffff'\n").unwrap_err().contains("no background"));
    assert!(Palette::from_colors_toml("mode = = 1").is_err());
}

#[test]
fn missing_keys_are_derived() {
    // Only a background: everything else comes from defaults and still reads.
    let p = Palette::from_colors_toml("background = \"#202020\"\nhyprland_active_border = \"rgba(1,2,3)\"\n").unwrap();
    let (t, w) = look(&p, None);
    assert!(t.accent.is_some() && t.text.is_some() && t.muted.is_some());
    assert_eq!(w.gradient.as_ref().unwrap().len(), 3);
    assert_reads("bg-only", &t, &w, false);
    // Only a foreground (dark text): a light theme with a default light background.
    let p = Palette::from_colors_toml("foreground = \"#333333\"\nmode = \"light\"\n").unwrap();
    let (t, w) = look(&p, None);
    assert_reads("fg-only", &t, &w, true);
    // A low-contrast foreground is nudged until it reads.
    let p = Palette::from_colors_toml("background = \"#303030\"\nforeground = \"#555555\"\n").unwrap();
    let (t, w) = look(&p, None);
    assert_ne!(t.text.as_deref(), Some("#555555"));
    assert_reads("low-contrast", &t, &w, false);
    assert!(Palette::from_colors_toml("accent = \"#ff0000\"\n").is_err(), "no background or foreground");
}

#[test]
fn every_bundled_theme_reads_and_resolves_as_a_preset() {
    assert_eq!(builtins().len(), BUILTINS.len());
    let mut lights = 0;
    for b in builtins() {
        assert_reads(&b.name, &b.theme, &b.wallpaper, b.light);
        lights += b.light as usize;
        assert_eq!(preset(&b.name), Some(b.theme.clone()));
        assert_eq!(preset_wallpaper(&b.name), Some(b.wallpaper.clone()));
        // Loads by name from tessel.toml, and the JSON schema accepts the name.
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("tessel.toml"), format!("[theme]\npreset = \"{}\"\n", b.name)).unwrap();
        load_dir(dir.path()).unwrap_or_else(|e| panic!("{}: {e}", b.name));
        assert!(global_json_schema().contains(&format!("|{}|", b.slug)) || global_json_schema().contains(&format!("({}|", b.slug)) || global_json_schema().contains(&format!("|{})", b.slug)), "schema lacks {}", b.slug);
    }
    assert_eq!(lights, 5, "catppuccin-latte, flexoki-light, lupine, rose-pine, white");
}

#[test]
fn unknown_omarchy_and_imported_names_are_rejected() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("tessel.toml"), "[theme]\npreset = \"omarchy-nope\"\n").unwrap();
    assert!(load_dir(dir.path()).unwrap_err().msg.contains("omarchy-nope"));
    std::fs::write(dir.path().join("tessel.toml"), "[theme]\npreset = \"imported-osaka-jade\"\n").unwrap();
    assert!(load_dir(dir.path()).unwrap_err().msg.contains("themes/osaka-jade.toml"));
}

fn osaka_import() -> ImportedTheme {
    let p = Palette::from_alacritty_toml(OSAKA).unwrap();
    ImportedTheme::new(
        "Osaka Jade".into(),
        "https://github.com/Justikun/omarchy-osaka-jade-theme".into(),
        p,
        vec![format!("{}.jpg", "a".repeat(64)), format!("{}.jpg", "b".repeat(64))],
    )
}

#[test]
fn imported_theme_file_round_trips_and_applies_by_name() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("themes")).unwrap();
    let imp = osaka_import();
    let text = imp.to_toml();
    assert!(text.contains("tile_opacity = 0.62\n") && text.contains("dim = 0.3\n"), "tidy floats:\n{text}");
    std::fs::write(dir.path().join("themes/osaka-jade.toml"), text).unwrap();
    std::fs::write(dir.path().join("tessel.toml"), "[theme]\npreset = \"imported-osaka-jade\"\n[devices.Tab.theme]\nradius = 4\n").unwrap();
    let cfg = load_dir(dir.path()).unwrap();
    assert_eq!(cfg.themes.get("imported-osaka-jade"), Some(&imp));
    assert!(cfg.preset_in_use("imported-osaka-jade"));
    assert!(!cfg.preset_in_use("omarchy-nord"));
    assert_eq!(cfg.preset_theme("imported-osaka-jade"), Some(imp.theme.clone()));
    let nav = tessel_core::NavState::new("home");
    let s = tessel_core::build_snapshot(&cfg, &nav, "Tab", 1, &[], 0);
    assert_eq!(s.theme.accent, imp.theme.accent.clone().unwrap());
    assert_eq!(s.theme.radius, 4);
    assert_eq!(s.wallpaper.landscape.kind, WallKind::Image);
    assert_eq!(s.wallpaper.landscape.image.as_deref(), imp.backgrounds.first().map(String::as_str));
    assert_eq!(s.themes.len(), 1);
    assert_eq!(s.themes[0].name, "imported-osaka-jade");
    assert_eq!(s.themes[0].label, "Osaka Jade");
    assert_eq!(s.themes[0].backgrounds.len(), 2);
    assert_eq!(s.themes[0].wallpaper, resolve_wallpaper(&[&imp.wallpaper], Orientation::Landscape));
}

#[test]
fn hand_edited_imported_theme_stays_valid_and_bad_files_are_reported() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("themes")).unwrap();
    // A hand-written minimal file is enough.
    std::fs::write(dir.path().join("themes/mine.toml"), "label = \"Mine\"\nsource = \"by hand\"\n[theme]\naccent = \"#ff0000\"\n").unwrap();
    std::fs::write(dir.path().join("tessel.toml"), "[theme]\npreset = \"imported-mine\"\n").unwrap();
    let cfg = load_dir(dir.path()).unwrap();
    assert_eq!(cfg.preset_theme("imported-mine").unwrap().accent.as_deref(), Some("#ff0000"));
    // Unknown keys, a preset inside, out-of-range values, bad file names: errors with the file.
    for (file, body, want) in [
        ("mine.toml", "label = \"x\"\nsource = \"y\"\nfoo = 1\n", "foo"),
        ("mine.toml", "label = \"x\"\nsource = \"y\"\n[theme]\npreset = \"ember\"\n", "preset"),
        ("mine.toml", "label = \"x\"\nsource = \"y\"\n[wallpaper]\ndim = 3.0\n", "dim"),
    ] {
        std::fs::write(dir.path().join("themes").join(file), body).unwrap();
        let e = load_dir(dir.path()).unwrap_err();
        assert!(e.msg.contains(want), "{want}: {}", e.msg);
        assert!(e.file.ends_with("mine.toml"));
    }
    std::fs::write(dir.path().join("themes/mine.toml"), "label = \"Mine\"\nsource = \"s\"\n").unwrap();
    std::fs::write(dir.path().join("themes/Bad Name.toml"), "label = \"x\"\nsource = \"y\"\n").unwrap();
    assert!(load_dir(dir.path()).unwrap_err().msg.contains("file names"));
}

/// The client's copy of the bundled looks (client/src/lib/omarchy.json: Customise thumbnails and
/// the instant preview) must match. `TESSEL_BLESS=1 cargo test -p tessel-core --test omarchy`
/// rewrites it.
#[test]
fn client_mirror_of_bundled_themes_is_current() {
    let list: Vec<serde_json::Value> = builtins()
        .iter()
        .map(|b| {
            let w = resolve_wallpaper(&[&b.wallpaper], Orientation::Landscape);
            let w: serde_json::Value = serde_json::from_str(&serde_json::to_string(&w).unwrap()).unwrap();
            let (kind, color, gradient, angle, dim) = (&w["kind"], &w["color"], &w["gradient"], &w["angle"], &w["dim"]);
            serde_json::json!({
                "name": b.name,
                "label": b.label,
                "blurb": if b.light { "Omarchy · light" } else { "Omarchy · dark" },
                // As the host sends it (serde_json writes f32 values shortest, e.g. 0.55).
                "theme": serde_json::from_str::<serde_json::Value>(&serde_json::to_string(&tessel_core::theme_of(&b.theme)).unwrap()).unwrap(),
                "wallpaper": { "kind": kind, "color": color, "gradient": gradient, "angle": angle, "dim": dim },
            })
        })
        .collect();
    let want = serde_json::to_string_pretty(&list).unwrap() + "\n";
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../client/src/lib/omarchy.json");
    if std::env::var_os("TESSEL_BLESS").is_some() {
        std::fs::write(&path, &want).unwrap();
    }
    let have = std::fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n");
    assert!(have == want, "client/src/lib/omarchy.json is stale: rerun with TESSEL_BLESS=1");
}
