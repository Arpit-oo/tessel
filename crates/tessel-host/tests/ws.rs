use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::path::Path;
use std::time::Duration;
use tessel_host::server::{spawn_test, TestHost};
use tokio::net::TcpStream;
use tokio_tungstenite::{tungstenite::Message, MaybeTlsStream, WebSocketStream};

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

const GLOBAL: &str = "[devices.default]\nstart_profile = \"home\"\n";

fn home(label: &str) -> String {
    format!(
        r#"name = "Home"
grid = {{ cols = 3, rows = 2 }}

[[tile]]
pos = [0, 0]
label = "{label}"
on.tap = {{ hotkey = "ctrl+a" }}

[[tile]]
pos = [1, 0]
label = "Apps"
on.tap = {{ folder = "apps" }}

[tile.folder]
id = "apps"
grid = {{ cols = 2, rows = 1 }}

[[tile.folder.tile]]
pos = [0, 0]
label = "Back"
on.tap = "back"

[[tile]]
pos = [2, 0]
label = "Media"
on.tap = {{ profile = "media" }}
"#
    )
}

const MEDIA: &str = "name = \"Media\"\ngrid = { cols = 1, rows = 1 }\n";

fn write_cfg(dir: &Path) {
    std::fs::create_dir_all(dir.join("profiles")).unwrap();
    std::fs::write(dir.join("tessel.toml"), GLOBAL).unwrap();
    std::fs::write(dir.join("profiles/home.toml"), home("Go")).unwrap();
    std::fs::write(dir.join("profiles/media.toml"), MEDIA).unwrap();
}

async fn host() -> (tempfile::TempDir, TestHost) {
    let dir = tempfile::tempdir().unwrap();
    write_cfg(dir.path());
    let h = spawn_test(dir.path()).await;
    (dir, h)
}

async fn connect(h: &TestHost, name: &str) -> Ws {
    let (_, token) = h.state.devices.add(name).unwrap();
    let (ws, _) = tokio_tungstenite::connect_async(format!("ws://{}/ws?token={token}", h.lan)).await.unwrap();
    ws
}

async fn next_json(ws: &mut Ws, secs: u64) -> Option<Value> {
    loop {
        match tokio::time::timeout(Duration::from_secs(secs), ws.next()).await {
            Ok(Some(Ok(Message::Text(t)))) => return Some(serde_json::from_str(t.as_str()).unwrap()),
            Ok(Some(Ok(_))) => continue,
            _ => return None,
        }
    }
}

/// Next message of type `t`, skipping others.
async fn expect(ws: &mut Ws, t: &str, secs: u64) -> Value {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(secs);
    loop {
        let left = deadline.saturating_duration_since(tokio::time::Instant::now()).as_secs().max(1);
        let v = next_json(ws, left).await.unwrap_or_else(|| panic!("no `{t}` message"));
        if v["t"] == t {
            return v;
        }
        assert!(tokio::time::Instant::now() < deadline, "no `{t}` message");
    }
}

async fn say(ws: &mut Ws, v: Value) {
    ws.send(Message::Text(v.to_string().into())).await.unwrap();
}

#[tokio::test]
async fn connect_gets_snapshot() {
    let (_d, h) = host().await;
    let mut ws = connect(&h, "a").await;
    let s = expect(&mut ws, "snapshot", 3).await;
    assert_eq!(s["profile"], "home");
    assert_eq!(s["tiles"].as_array().unwrap().len(), 3);
    assert_eq!(s["tiles"][0]["id"], "home/0,0");
    assert_eq!(s["theme"]["font"], "Plus Jakarta Sans");
    assert_eq!(s["device_name"], "a");
    assert_eq!(s["scope"], "shared");
    assert_eq!(s["pages"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn nav_folder_pushes_new_snapshot() {
    let (_d, h) = host().await;
    let mut ws = connect(&h, "a").await;
    expect(&mut ws, "snapshot", 3).await;
    // Press on a folder tile navigates.
    say(&mut ws, json!({"t":"press","tile":"home/1,0","kind":"tap"})).await;
    let s = expect(&mut ws, "snapshot", 3).await;
    assert_eq!(s["path"], json!(["apps"]));
    assert_eq!(s["tiles"][0]["id"], "home/apps/0,0");
    // Press on the folder's back tile.
    say(&mut ws, json!({"t":"press","tile":"home/apps/0,0","kind":"tap"})).await;
    assert_eq!(expect(&mut ws, "snapshot", 3).await["path"], json!([]));
    // Explicit nav messages.
    say(&mut ws, json!({"t":"nav","cmd":{"folder":"apps"}})).await;
    assert_eq!(expect(&mut ws, "snapshot", 3).await["path"], json!(["apps"]));
    say(&mut ws, json!({"t":"nav","cmd":"back"})).await;
    assert_eq!(expect(&mut ws, "snapshot", 3).await["path"], json!([]));
    say(&mut ws, json!({"t":"nav","cmd":{"profile":"media"}})).await;
    assert_eq!(expect(&mut ws, "snapshot", 3).await["profile"], "media");
}

#[tokio::test]
async fn unchanged_snapshot_is_not_resent() {
    let (_d, h) = host().await;
    let mut ws = connect(&h, "a").await;
    expect(&mut ws, "snapshot", 3).await;
    say(&mut ws, json!({"t":"nav","cmd":"back"})).await; // no-op at the root
    say(&mut ws, json!({"t":"press","tile":"home/0,0","kind":"tap"})).await; // non-nav: handler only
    assert!(next_json(&mut ws, 1).await.is_none());
}

#[tokio::test]
async fn bad_edit_keeps_old_and_banners() {
    let (d, h) = host().await;
    let mut ws = connect(&h, "a").await;
    expect(&mut ws, "snapshot", 3).await;
    std::fs::write(d.path().join("profiles/home.toml"), "name = \"Home\"\ngrid = = 3\n").unwrap();
    let s = expect_snapshot_where(&mut ws, |s| !s["banners"].as_array().unwrap().is_empty()).await;
    let b = &s["banners"][0];
    assert_eq!(b["level"], "error");
    let text = b["text"].as_str().unwrap();
    assert!(text.starts_with("profiles/home.toml:2 "), "{text}");
    // Old config still serves.
    assert_eq!(s["profile"], "home");
    assert_eq!(s["tiles"][0]["label"], "Go");
    say(&mut ws, json!({"t":"nav","cmd":"toggle_lock"})).await;
    let s = expect(&mut ws, "snapshot", 3).await;
    assert_eq!(s["locked"], true);
    assert_eq!(s["profile"], "home");
    assert_eq!(s["tiles"][0]["label"], "Go");
}

/// Next snapshot satisfying `pred`, within 3 s.
async fn expect_snapshot_where(ws: &mut Ws, pred: impl Fn(&Value) -> bool) -> Value {
    for _ in 0..10 {
        let s = expect(ws, "snapshot", 3).await;
        if pred(&s) {
            return s;
        }
    }
    panic!("no matching snapshot");
}

fn no_banners(s: &Value) -> bool {
    s["banners"].as_array().unwrap().is_empty()
}

#[tokio::test]
async fn late_device_sees_config_error() {
    let (d, h) = host().await;
    let mut early = connect(&h, "a").await;
    expect(&mut early, "snapshot", 3).await;
    std::fs::write(d.path().join("profiles/home.toml"), "name = \"Home\"
grid = = 3
").unwrap();
    expect_snapshot_where(&mut early, |s| !no_banners(s)).await;
    let mut late = connect(&h, "b").await;
    let s = expect(&mut late, "snapshot", 3).await;
    assert_eq!(s["banners"][0]["level"], "error");
    assert_eq!(s["profile"], "home");
    assert_eq!(s["tiles"][0]["label"], "Go");
}

#[tokio::test]
async fn fixing_file_clears_banner() {
    let (d, h) = host().await;
    let mut ws = connect(&h, "a").await;
    expect(&mut ws, "snapshot", 3).await;
    std::fs::write(d.path().join("profiles/home.toml"), "name = \"Home\"
grid = = 3
").unwrap();
    expect_snapshot_where(&mut ws, |s| !no_banners(s)).await;
    // Fix back to the identical previous content: banner must still clear.
    std::fs::write(d.path().join("profiles/home.toml"), home("Go")).unwrap();
    let s = expect_snapshot_where(&mut ws, no_banners).await;
    assert_eq!(s["tiles"][0]["label"], "Go");
}

#[tokio::test]
async fn startup_with_invalid_config_shows_banner() {
    let dir = tempfile::tempdir().unwrap();
    write_cfg(dir.path());
    std::fs::write(dir.path().join("profiles/home.toml"), "name = \"Home\"
grid = = 3
").unwrap();
    let h = spawn_test(dir.path()).await;
    let mut ws = connect(&h, "a").await;
    let s = expect(&mut ws, "snapshot", 3).await;
    assert_eq!(s["banners"][0]["level"], "error");
    assert!(s["banners"][0]["text"].as_str().unwrap().starts_with("profiles/home.toml:2 "));
    // Fixing the file recovers.
    std::fs::write(dir.path().join("profiles/home.toml"), home("Go")).unwrap();
    let s = expect_snapshot_where(&mut ws, no_banners).await;
    assert_eq!(s["profile"], "home");
    assert_eq!(s["tiles"].as_array().unwrap().len(), 3);
}

#[tokio::test]
async fn good_edit_pushes_snapshot_within_1s() {
    let (d, h) = host().await;
    let mut ws = connect(&h, "a").await;
    let rev = expect(&mut ws, "snapshot", 3).await["rev"].as_u64().unwrap();
    std::fs::write(d.path().join("profiles/home.toml"), home("Renamed")).unwrap();
    let s = expect(&mut ws, "snapshot", 1).await;
    assert_eq!(s["tiles"][0]["label"], "Renamed");
    assert!(s["rev"].as_u64().unwrap() > rev, "reload bumps rev");
}

#[tokio::test]
async fn device_only_page_and_start_profile() {
    let (d, h) = host().await;
    let dev = d.path().join("devices/Arpit's Tab/profiles");
    std::fs::create_dir_all(&dev).unwrap();
    std::fs::write(dev.join("home.toml"), "name = \"Tab Home\"
grid = { cols = 1, rows = 1 }
").unwrap();
    std::fs::write(dev.join("solo.toml"), "name = \"Solo\"
grid = { cols = 1, rows = 1 }
").unwrap();
    std::fs::write(d.path().join("tessel.toml"), format!("{GLOBAL}[devices.\"Arpit's Tab\"]
start_profile = \"solo\"
")).unwrap();
    tessel_host::reload::reload_now(&h.state);
    let mut tab = connect(&h, "Arpit's Tab").await;
    let s = expect(&mut tab, "snapshot", 3).await;
    assert_eq!((s["profile"].as_str(), s["scope"].as_str()), (Some("solo"), Some("device")));
    say(&mut tab, json!({"t":"nav","cmd":{"profile":"home"}})).await;
    assert_eq!(expect(&mut tab, "snapshot", 3).await["profile_name"], "Tab Home");
    // other devices keep the shared page and the default start profile
    let mut other = connect(&h, "other").await;
    let s = expect(&mut other, "snapshot", 3).await;
    assert_eq!((s["profile_name"].as_str(), s["scope"].as_str()), (Some("Home"), Some("shared")));
    say(&mut other, json!({"t":"nav","cmd":{"profile":"solo"}})).await;
    assert_eq!(expect(&mut other, "banner", 3).await["level"], "error");
}

#[tokio::test]
async fn two_devices_independent_nav() {
    let (_d, h) = host().await;
    let mut a = connect(&h, "a").await;
    let mut b = connect(&h, "b").await;
    expect(&mut a, "snapshot", 3).await;
    expect(&mut b, "snapshot", 3).await;
    say(&mut a, json!({"t":"nav","cmd":{"folder":"apps"}})).await;
    assert_eq!(expect(&mut a, "snapshot", 3).await["path"], json!(["apps"]));
    assert!(next_json(&mut b, 1).await.is_none(), "b must not move");
    say(&mut b, json!({"t":"nav","cmd":{"profile":"media"}})).await;
    assert_eq!(expect(&mut b, "snapshot", 3).await["profile"], "media");
    assert!(next_json(&mut a, 1).await.is_none(), "a must not move");
}

#[tokio::test]
async fn same_token_twice_is_two_sessions() {
    let (_d, h) = host().await;
    let (_, token) = h.state.devices.add("x").unwrap();
    let url = format!("ws://{}/ws?token={token}", h.lan);
    let (mut a, _) = tokio_tungstenite::connect_async(&url).await.unwrap();
    let (mut b, _) = tokio_tungstenite::connect_async(&url).await.unwrap();
    expect(&mut a, "snapshot", 3).await;
    expect(&mut b, "snapshot", 3).await;
    say(&mut a, json!({"t":"nav","cmd":{"folder":"apps"}})).await;
    expect(&mut a, "snapshot", 3).await;
    assert!(next_json(&mut b, 1).await.is_none());
}

#[tokio::test]
async fn host_can_push_to_one_or_all() {
    use tessel_host::protocol::{Out, ServerMsg};
    let (_d, h) = host().await;
    let (id, token) = h.state.devices.add("x").unwrap();
    let (mut a, _) = tokio_tungstenite::connect_async(format!("ws://{}/ws?token={token}", h.lan)).await.unwrap();
    let mut b = connect(&h, "y").await;
    expect(&mut a, "snapshot", 3).await;
    expect(&mut b, "snapshot", 3).await;
    h.state.send_to(&id, ServerMsg::Haptic { pattern: "buzz".into() });
    assert_eq!(expect(&mut a, "haptic", 2).await["pattern"], "buzz");
    assert!(next_json(&mut b, 1).await.is_none());
    h.state.broadcast(ServerMsg::banner("info", "hi"));
    assert_eq!(expect(&mut a, "banner", 2).await["text"], "hi");
    assert_eq!(expect(&mut b, "banner", 2).await["text"], "hi");
    h.state.broadcast(Out::Binary(vec![1, 2, 3]));
    for ws in [&mut a, &mut b] {
        match tokio::time::timeout(Duration::from_secs(2), ws.next()).await.unwrap().unwrap().unwrap() {
            Message::Binary(v) => assert_eq!(&v[..], &[1, 2, 3]),
            m => panic!("expected binary, got {m:?}"),
        }
    }
}

/// Config and rev are one atomic unit: a reader racing a stream of swaps always sees the rev
/// that was stored with the config it got.
#[tokio::test]
async fn config_and_rev_swap_together() {
    let (_d, h) = host().await;
    let base = h.state.config.load().config.clone();
    let r0 = h.state.rev();
    let st = h.state.clone();
    let writer = std::thread::spawn(move || {
        for i in 1..=500u64 {
            let mut c = base.clone();
            c.profiles.get_mut("home").unwrap().name = format!("m{i}");
            assert_eq!(st.store_config(c), r0 + i);
        }
    });
    let mut checked = 0;
    while !writer.is_finished() || checked == 0 {
        let cfg = h.state.config.load();
        let name = &cfg.profiles["home"].name;
        if let Some(i) = name.strip_prefix('m') {
            assert_eq!(cfg.rev, r0 + i.parse::<u64>().unwrap(), "rev must match its config");
            checked += 1;
        }
    }
    writer.join().unwrap();
    assert_eq!(h.state.rev(), r0 + 500);
}

#[tokio::test]
async fn lyrics_screen_and_look_in_snapshot() {
    let (_d, h) = host().await;
    let mut ws = connect(&h, "a").await;
    let s = expect(&mut ws, "snapshot", 3).await;
    assert_eq!(s["lyrics"], json!({"style":"fisheye","font":"jakarta","background":"auto","glow":"music"}));
    say(&mut ws, json!({"t":"nav","cmd":{"open_screen":"lyrics"}})).await;
    assert_eq!(expect(&mut ws, "snapshot", 3).await["screen"], "lyrics");
    say(&mut ws, json!({"t":"nav","cmd":{"open_screen":"deck"}})).await;
    assert_eq!(expect(&mut ws, "snapshot", 3).await["screen"], "deck");
    // This device's look follows an edit.
    let rev = s["rev"].as_u64().unwrap();
    say(&mut ws, json!({"t":"edit","rev":rev,"op":{"op":"set_lyrics","patch":{"style":"chat"}}})).await;
    let s = expect_snapshot_where(&mut ws, |s| s["lyrics"]["style"] == "chat").await;
    assert_eq!(s["lyrics"]["font"], "jakarta");
}

#[tokio::test]
async fn home_returns_to_start_profile_and_deck() {
    let (_d, h) = host().await;
    let mut ws = connect(&h, "a").await;
    expect(&mut ws, "snapshot", 3).await;
    say(&mut ws, json!({"t":"nav","cmd":{"profile":"media"}})).await;
    expect_snapshot_where(&mut ws, |s| s["profile"] == "media").await;
    say(&mut ws, json!({"t":"nav","cmd":{"open_screen":"agents"}})).await;
    expect_snapshot_where(&mut ws, |s| s["screen"] == "agents").await;
    say(&mut ws, json!({"t":"nav","cmd":"home"})).await;
    let s = expect_snapshot_where(&mut ws, |s| s["profile"] == "home" && s["screen"] == "deck").await;
    assert!(s["path"].as_array().unwrap().is_empty());
}
