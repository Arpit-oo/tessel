use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::time::Duration;
use tessel_host::context_watch::apply_foreground;
use tessel_host::server::{spawn_test, TestHost};
use tokio::net::TcpStream;
use tokio_tungstenite::{tungstenite::Message, MaybeTlsStream, WebSocketStream};

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

const GLOBAL: &str = "[devices.default]\nstart_profile = \"home\"\n\n[[context]]\napp = \"Code.exe\"\nprofile = \"coding\"\n";
const PROFILE: &str = "name = \"P\"\ngrid = { cols = 1, rows = 1 }\n";

async fn host() -> (tempfile::TempDir, TestHost) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("profiles")).unwrap();
    std::fs::write(dir.path().join("tessel.toml"), GLOBAL).unwrap();
    std::fs::write(dir.path().join("profiles/home.toml"), PROFILE).unwrap();
    std::fs::write(dir.path().join("profiles/coding.toml"), PROFILE).unwrap();
    let h = spawn_test(dir.path()).await;
    (dir, h)
}

async fn connect(h: &TestHost, name: &str) -> Ws {
    let (_, token) = h.state.devices.add(name).unwrap();
    let (ws, _) = tokio_tungstenite::connect_async(format!("ws://{}/ws?token={token}", h.lan)).await.unwrap();
    ws
}

async fn snapshot(ws: &mut Ws, secs: u64) -> Option<Value> {
    loop {
        match tokio::time::timeout(Duration::from_secs(secs), ws.next()).await {
            Ok(Some(Ok(Message::Text(t)))) => {
                let v: Value = serde_json::from_str(t.as_str()).unwrap();
                if v["t"] == "snapshot" {
                    return Some(v);
                }
            }
            Ok(Some(Ok(_))) => continue,
            _ => return None,
        }
    }
}

#[tokio::test]
async fn foreground_switches_unlocked_device() {
    let (_d, h) = host().await;
    let mut ws = connect(&h, "a").await;
    assert_eq!(snapshot(&mut ws, 3).await.unwrap()["profile"], "home");
    assert_eq!(apply_foreground(&h.state, "code.exe"), 1); // case-insensitive
    assert_eq!(snapshot(&mut ws, 3).await.unwrap()["profile"], "coding");
}

#[tokio::test]
async fn locked_device_stays() {
    let (_d, h) = host().await;
    let mut ws = connect(&h, "a").await;
    snapshot(&mut ws, 3).await.unwrap();
    ws.send(Message::Text(json!({"t":"nav","cmd":"toggle_lock"}).to_string().into())).await.unwrap();
    snapshot(&mut ws, 3).await.unwrap(); // lock state is part of the snapshot
    assert_eq!(apply_foreground(&h.state, "Code.exe"), 0);
    assert!(snapshot(&mut ws, 1).await.is_none());
}

#[tokio::test]
async fn same_exe_twice_no_extra_push() {
    let (_d, h) = host().await;
    let mut ws = connect(&h, "a").await;
    snapshot(&mut ws, 3).await.unwrap();
    assert_eq!(apply_foreground(&h.state, "Code.exe"), 1);
    assert_eq!(snapshot(&mut ws, 3).await.unwrap()["profile"], "coding");
    assert_eq!(apply_foreground(&h.state, "Code.exe"), 0);
    assert!(snapshot(&mut ws, 1).await.is_none());
    // Unmatched exes leave the profile alone.
    assert_eq!(apply_foreground(&h.state, "notepad.exe"), 0);
}

/// A device that connects after the foreground app changed starts on that app's profile.
#[tokio::test]
async fn new_device_follows_current_foreground() {
    let (_d, h) = host().await;
    assert_eq!(apply_foreground(&h.state, "Code.exe"), 0); // nobody connected yet
    let mut ws = connect(&h, "late").await;
    assert_eq!(snapshot(&mut ws, 3).await.unwrap()["profile"], "coding");
}

/// A rule naming one device's device-only page moves only that device; the others stay put.
#[tokio::test]
async fn device_only_context_page_moves_only_its_device() {
    let (d, h) = host().await;
    std::fs::create_dir_all(d.path().join("devices/Tab/profiles")).unwrap();
    std::fs::write(d.path().join("devices/Tab/profiles/paint.toml"), PROFILE).unwrap();
    std::fs::write(
        d.path().join("tessel.toml"),
        format!("{GLOBAL}\n[[context]]\napp = \"mspaint.exe\"\nprofile = \"paint\"\n"),
    )
    .unwrap();
    tessel_host::reload::reload_now(&h.state);
    let mut tab = connect(&h, "Tab").await;
    let mut other = connect(&h, "other").await;
    snapshot(&mut tab, 3).await.unwrap();
    snapshot(&mut other, 3).await.unwrap();
    other.send(Message::Text(json!({"t":"nav","cmd":{"profile":"coding"}}).to_string().into())).await.unwrap();
    assert_eq!(snapshot(&mut other, 3).await.unwrap()["profile"], "coding");
    assert_eq!(apply_foreground(&h.state, "mspaint.exe"), 1);
    assert_eq!(snapshot(&mut tab, 3).await.unwrap()["profile"], "paint");
    assert!(snapshot(&mut other, 1).await.is_none(), "other device must stay on its page");
}
