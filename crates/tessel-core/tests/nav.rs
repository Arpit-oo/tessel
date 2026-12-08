use tessel_core::config::*;
use tessel_core::*;

fn cfg() -> Config {
    let work: Profile = toml::from_str(r#"
name = "Work"
grid = { cols = 4, rows = 2 }
[[tile]]
pos = [0, 0]
label = "Apps"
on = { tap = { folder = "apps" } }
[tile.folder]
id = "apps"
grid = { cols = 2, rows = 2 }
[[tile.folder.tile]]
pos = [1, 0]
label = "Calc"
on = { tap = { hotkey = "ctrl+c" } }
"#).unwrap();
    let game: Profile = toml::from_str("name = \"Game\"\ngrid = { cols = 3, rows = 3 }").unwrap();
    let mut c = Config::default();
    c.profiles.insert("work".into(), work);
    c.profiles.insert("game".into(), game);
    c
}

fn rules() -> Vec<ContextRule> {
    vec![
        ContextRule { app: "Game.exe".into(), profile: "game".into() },
        ContextRule { app: "game.exe".into(), profile: "work".into() },
    ]
}

#[test]
fn folder_then_back_returns() {
    let c = cfg();
    let mut n = NavState::new("work");
    n.apply(NavCmd::Folder("apps".into()), &c, "").unwrap();
    assert_eq!(n.folder_stack, vec!["apps"]);
    let s = build_snapshot(&c, &n, "", 0, &[], 0);
    assert_eq!(s.grid, Grid { cols: 2, rows: 2 });
    assert_eq!(s.tiles[0].id, "work/apps/1,0");
    assert!(s.tiles[0].has.tap && !s.tiles[0].has.long);
    n.apply(NavCmd::Back, &c, "").unwrap();
    assert!(n.folder_stack.is_empty());
    assert_eq!(build_snapshot(&c, &n, "", 0, &[], 0).tiles[0].id, "work/0,0");
    assert!(n.apply(NavCmd::Folder("nope".into()), &c, "").is_err());
}

#[test]
fn profile_switch_clears_stack() {
    let c = cfg();
    let mut n = NavState::new("work");
    n.apply(NavCmd::Folder("apps".into()), &c, "").unwrap();
    n.apply(NavCmd::Profile("game".into()), &c, "").unwrap();
    assert!(n.folder_stack.is_empty());
    assert_eq!(n.profile, "game");
    assert!(n.apply(NavCmd::Profile("zzz".into()), &c, "").is_err());
}

#[test]
fn locked_ignores_context() {
    let c = cfg();
    let mut n = NavState::new("work");
    n.apply(NavCmd::ToggleLock, &c, "").unwrap();
    assert!(!n.follow_context("game.exe", &rules()));
    assert_eq!(n.profile, "work");
    n.apply(NavCmd::ToggleLock, &c, "").unwrap();
    assert!(n.follow_context("Game.exe", &rules()));
    assert_eq!(n.profile, "game");
}

#[test]
fn context_case_insensitive() {
    assert_eq!(match_context(&rules(), "GAME.EXE"), Some("game")); // first wins
    assert_eq!(match_context(&rules(), "other.exe"), None);
}

#[test]
fn snapshot_equal_when_nothing_changed() {
    let c = cfg();
    let n = NavState::new("work");
    let a = build_snapshot(&c, &n, "", 0, &[], 0);
    let mut b = build_snapshot(&c, &n, "", 0, &[], 0);
    b.server_time_ms += 5000;
    assert_eq!(a, b);
    let banner = [Banner { level: "warn".into(), text: "x".into() }];
    assert_ne!(a, build_snapshot(&c, &n, "", 0, &banner, 0));
    assert_ne!(a, build_snapshot(&c, &n, "", 0, &[], 1));
    serde_json::to_string(&a).unwrap();
}
