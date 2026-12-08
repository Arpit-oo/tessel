//! PC settings window: the editor served on the loopback listener, its `/ws-local` session
//! ("as device", never runs tile actions) and the viewports devices report for its preview.
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tessel_host::app::{ClientHandler, Session};
use tessel_host::devices::Devices;
use tessel_host::server::{spawn_test, TestHost};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::{tungstenite::Message, MaybeTlsStream, WebSocketStream};

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

const GLOBAL: &str = "[devices.default]\nstart_profile = \"home\"\n";
const HOME: &str = r#"name = "Home"
grid = { cols = 3, rows = 2 }

[[tile]]
pos = [0, 0]
label = "Go"
on.tap = { hotkey = "ctrl+a" }

[[tile]]
pos = [1, 0]
label = "Apps"
on.tap = { folder = "apps" }

[tile.folder]
id = "apps"
grid = { cols = 2, rows = 1 }

[[tile.folder.tile]]
pos = [0, 0]
label = "Back"
on.tap = "back"

[[tile]]
pos = [2, 0]
label = "Vol"
widget = { kind = "volume" }
"#;
const EXTRA: &str = "name = \"Tab only\"\ngrid = { cols = 1, rows = 1 }\n";

fn write_cfg(dir: &Path) {
    std::fs::create_dir_all(dir.join("profiles")).unwrap();
    std::fs::create_dir_all(dir.join("devices/Tab/profiles")).unwrap();
    std::fs::write(dir.join("tessel.toml"), GLOBAL).unwrap();
    std::fs::write(dir.join("profiles/home.toml"), HOME).unwrap();
    std::fs::write(dir.join("devices/Tab/profiles/extra.toml"), EXTRA).unwrap();
}

async fn host() -> (tempfile::TempDir, TestHost) {
    let dir = tempfile::tempdir().unwrap();
    write_cfg(dir.path());
    let h = spawn_test(dir.path()).await;
    (dir, h)
}

/// Raw HTTP/1.1 GET; returns (status, body).
async fn get(addr: SocketAddr, host: &str, path: &str) -> (u16, String) {
    let mut s = TcpStream::connect(addr).await.unwrap();
    let req = format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
    s.write_all(req.as_bytes()).await.unwrap();
    let mut buf = Vec::new();
    s.read_to_end(&mut buf).await.unwrap();
    let text = String::from_utf8_lossy(&buf).to_string();
    let status = text.split_whitespace().nth(1).unwrap().parse().unwrap();
    let body = text.split_once("\r\n\r\n").map(|x| x.1.to_string()).unwrap_or_default();
    (status, body)
}

async fn pc_editor(h: &TestHost, origin: Option<&str>) -> Result<Ws, u16> {
    let mut req = format!("ws://{}/ws-local", h.lo).into_client_request().unwrap();
    if let Some(o) = origin {
        req.headers_mut().insert("Origin", HeaderValue::from_str(o).unwrap());
    }
    match tokio_tungstenite::connect_async(req).await {
        Ok((ws, _)) => Ok(ws),
        Err(tokio_tungstenite::tungstenite::Error::Http(r)) => Err(r.status().as_u16()),
        Err(e) => panic!("{e}"),
    }
}

async fn device(h: &TestHost, name: &str) -> Ws {
    device_with_id(h, name).await.1
}

async fn device_with_id(h: &TestHost, name: &str) -> (tessel_host::devices::DeviceId, Ws) {
    let (id, token) = h.state.devices.add(name).unwrap();
    let (ws, _) = tokio_tungstenite::connect_async(format!("ws://{}/ws?token={token}", h.lan)).await.unwrap();
    (id, ws)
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

/// Next snapshot for which `ok` holds.
async fn snapshot_where(ws: &mut Ws, ok: impl Fn(&Value) -> bool) -> Value {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let s = expect(ws, "snapshot", 5).await;
        if ok(&s) {
            return s;
        }
        assert!(tokio::time::Instant::now() < deadline, "no matching snapshot");
    }
}

async fn say(ws: &mut Ws, v: Value) {
    ws.send(Message::Text(v.to_string().into())).await.unwrap();
}

fn page_keys(s: &Value) -> Vec<String> {
    s["pages"].as_array().unwrap().iter().map(|p| p["key"].as_str().unwrap().to_string()).collect()
}

#[tokio::test]
async fn settings_page_served_on_loopback_only() {
    let (_d, h) = host().await;
    let lo_host = format!("127.0.0.1:{}", h.lo.port());
    let (status, body) = get(h.lo, &lo_host, "/settings").await;
    assert_eq!(status, 200);
    assert!(body.contains("id=\"app\""), "the client's index.html: {body}");
    // Its scripts and styles come from the same listener.
    let asset = tessel_host::embed::names().find(|n| n.starts_with("assets/") && n.ends_with(".js")).unwrap();
    assert_eq!(get(h.lo, &lo_host, &format!("/{asset}")).await.0, 200);
    // DNS-rebinding guard.
    assert_eq!(get(h.lo, "evil.example", "/settings").await.0, 403);
    // Never on the LAN listener (neither the page nor its socket).
    let lan_host = format!("127.0.0.1:{}", h.lan.port());
    assert_eq!(get(h.lan, &lan_host, "/settings").await.0, 404);
    assert_eq!(get(h.lan, &lan_host, "/ws-local").await.0, 404);
}

#[tokio::test]
async fn ws_local_rejects_foreign_origin() {
    let (_d, h) = host().await;
    assert_eq!(pc_editor(&h, Some("http://evil.example")).await.err(), Some(403));
    let wrong_port = format!("http://127.0.0.1:{}", h.lo.port() + 1);
    assert_eq!(pc_editor(&h, Some(&wrong_port)).await.err(), Some(403));
    // Our own origin, or none, is let in.
    let mut ws = pc_editor(&h, Some(&format!("http://127.0.0.1:{}", h.lo.port()))).await.unwrap();
    let s = expect(&mut ws, "snapshot", 3).await;
    assert_eq!(s["device_name"], "", "starts on the shared view");
    assert!(s["devices"].is_array(), "the PC editor gets the device list");
    assert!(pc_editor(&h, None).await.is_ok());
    // A PC editor is not a device that could answer a permission card.
    assert_eq!(h.state.live_session_count(), 0);
}

#[tokio::test]
async fn as_device_switches_scope_and_pages() {
    let (d, h) = host().await;
    let mut tab = device(&h, "Tab").await;
    let t = expect(&mut tab, "snapshot", 3).await;
    assert!(t.get("devices").is_none(), "devices only go to the PC editor");
    let mut pc = pc_editor(&h, None).await.unwrap();
    let s = expect(&mut pc, "snapshot", 3).await;
    assert_eq!(page_keys(&s), vec!["home"], "shared view: no device-only pages");
    assert_eq!(s["devices"], json!([{"name": "Tab", "viewport": null}]));

    say(&mut pc, json!({"t":"as_device","name":"Tab"})).await;
    let s = snapshot_where(&mut pc, |s| s["device_name"] == "Tab").await;
    assert_eq!(page_keys(&s), vec!["extra", "home"]);
    let extra = s["pages"].as_array().unwrap().iter().find(|p| p["key"] == "extra").unwrap().clone();
    assert_eq!(extra["scope"], "device");

    // "This device" goes to that device's layer, recorded as the PC editor's edit.
    let rev = s["rev"].as_u64().unwrap();
    say(&mut pc, json!({"t":"edit","rev":rev,"op":{"op":"set_theme","scope":"device","patch":{"accent":"#22d3ee"}}})).await;
    let r = expect(&mut pc, "edit_result", 3).await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["can_undo"], true);
    let cfg = std::fs::read_to_string(d.path().join("tessel.toml")).unwrap();
    assert!(cfg.contains("[devices.Tab.theme]") && cfg.contains("#22d3ee"), "{cfg}");
    let hist: Vec<String> = std::fs::read_dir(d.path().join("history"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(hist.len() == 1 && hist[0].ends_with("-pc-editor.json"), "{hist:?}");
    // The tablet sees it live.
    snapshot_where(&mut tab, |s| s["theme"]["accent"] == "#22d3ee").await;

    // Back to shared: no device layer.
    say(&mut pc, json!({"t":"as_device","name":null})).await;
    let s = snapshot_where(&mut pc, |s| s["device_name"] == "").await;
    assert_eq!(page_keys(&s), vec!["home"]);
    assert_ne!(s["theme"]["accent"], "#22d3ee");

    // Only paired devices can be picked.
    say(&mut pc, json!({"t":"as_device","name":"Nobody"})).await;
    let b = expect(&mut pc, "banner", 3).await;
    assert_eq!(b["level"], "error");

    // A device can't switch who it is.
    say(&mut tab, json!({"t":"as_device","name":null})).await;
    say(&mut tab, json!({"t":"nav","cmd":{"profile":"extra"}})).await;
    let s = expect(&mut tab, "snapshot", 3).await;
    assert_eq!((s["device_name"].as_str(), s["profile"].as_str()), (Some("Tab"), Some("extra")));
}

#[derive(Default)]
struct Recorder(Mutex<Vec<String>>);
impl ClientHandler for Recorder {
    fn action(&self, _s: &Session, tile: &str, _a: tessel_core::config::Action) {
        self.0.lock().unwrap().push(tile.to_string());
    }
}

#[tokio::test]
async fn pc_editor_press_never_fires() {
    let (_d, h) = host().await;
    let rec = Arc::new(Recorder::default());
    h.state.set_handler(rec.clone());
    let mut pc = pc_editor(&h, None).await.unwrap();
    expect(&mut pc, "snapshot", 3).await;
    for kind in ["tap", "long", "double", "hold"] {
        say(&mut pc, json!({"t":"press","tile":"home/0,0","kind":kind})).await;
    }
    say(&mut pc, json!({"t":"press","tile":"home/1,0","kind":"tap"})).await; // folder: no nav either
    say(&mut pc, json!({"t":"slider","tile":"home/2,0","value":0.1})).await;
    assert!(next_json(&mut pc, 1).await.is_none(), "nothing happens");
    assert!(rec.0.lock().unwrap().is_empty());
    // The same press from a device does run.
    let mut tab = device(&h, "Tab").await;
    expect(&mut tab, "snapshot", 3).await;
    say(&mut tab, json!({"t":"press","tile":"home/0,0","kind":"tap"})).await;
    tokio::time::timeout(Duration::from_secs(3), async {
        while rec.0.lock().unwrap().is_empty() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("device press runs");
}

#[tokio::test]
async fn viewport_persisted_per_device_name() {
    let (d, h) = host().await;
    let mut pc = pc_editor(&h, None).await.unwrap();
    expect(&mut pc, "snapshot", 3).await;
    let (id, mut tab) = device_with_id(&h, "Tab").await;
    expect(&mut tab, "snapshot", 3).await;
    say(&mut tab, json!({"t":"viewport","w":1340,"h":800,"dpr":1.5})).await;
    // The PC editor's device list follows live.
    let s = snapshot_where(&mut pc, |s| s["devices"][0]["viewport"].is_object()).await;
    assert_eq!(s["devices"], json!([{"name":"Tab","viewport":{"w":1340,"h":800,"dpr":1.5}}]));
    // A PC editor can't report one (it is not a device).
    say(&mut pc, json!({"t":"viewport","w":10,"h":10,"dpr":1.0})).await;
    // Stored by name in devices.toml: survives a restart and a re-pairing under the same name.
    let reloaded = Devices::load(d.path()).unwrap();
    let vp = reloaded.viewport_of("Tab").unwrap();
    assert_eq!((vp.w, vp.h, vp.dpr), (1340, 800, 1.5));
    h.state.unpair(&id).unwrap();
    h.state.devices.add("Tab").unwrap();
    assert_eq!(h.state.devices.viewport_of("Tab").map(|v| v.w), Some(1340));
    assert!(h.state.devices.viewport_of("Nobody").is_none());
}

/// Raw HTTP/1.1 request; returns (status, full response text incl. headers).
async fn raw(addr: SocketAddr, method: &str, host: &str, path: &str, body: &str) -> (u16, String) {
    let mut s = TcpStream::connect(addr).await.unwrap();
    let req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    s.write_all(req.as_bytes()).await.unwrap();
    let mut buf = Vec::new();
    s.read_to_end(&mut buf).await.unwrap();
    let text = String::from_utf8_lossy(&buf).to_string();
    (text.split_whitespace().nth(1).unwrap().parse().unwrap(), text)
}

#[tokio::test]
async fn loopback_pages_cannot_be_framed() {
    let (_d, h) = host().await;
    let lo_host = format!("127.0.0.1:{}", h.lo.port());
    for path in ["/settings", "/pair"] {
        let (status, resp) = raw(h.lo, "GET", &lo_host, path, "").await;
        assert_eq!(status, 200, "{path}");
        let head = resp.split("\r\n\r\n").next().unwrap().to_ascii_lowercase();
        assert!(head.contains("x-frame-options: deny"), "{path}: {head}");
        assert!(head.contains("content-security-policy: frame-ancestors 'none'"), "{path}: {head}");
    }
}

#[tokio::test]
async fn pc_editor_cannot_answer_permission_cards() {
    let (_d, h) = host().await;
    // A device is connected, so the hook waits for an answer.
    let mut tab = device(&h, "Tab").await;
    expect(&mut tab, "snapshot", 3).await;
    let mut pc = pc_editor(&h, None).await.unwrap();
    let first = expect(&mut pc, "snapshot", 3).await;
    let st = h.state.clone();
    let hook = tokio::spawn(async move {
        let v = json!({"session_id":"s1","cwd":"C:/code/p","hook_event_name":"PermissionRequest","tool_name":"Bash","tool_input":{"command":"rm -rf x"}});
        st.agents.request(v, Duration::from_secs(10), 1).await
    });
    // The device gets the card with its id; the PC editor only a badge count.
    let card = loop {
        let m = expect(&mut tab, "agents", 3).await;
        if let Some(p) = m["pending"].as_array().and_then(|p| p.first()) {
            break p["req_id"].as_str().unwrap().to_string();
        }
    };
    let s = snapshot_where(&mut pc, |s| s["agents_badge"] == 1).await;
    assert!(!s.to_string().contains(&card), "no request id in the PC editor's snapshot");
    assert!(!first.to_string().contains(&card));
    // Nothing the PC editor ever received names the request.
    while let Some(m) = next_json(&mut pc, 1).await {
        assert_ne!(m["t"], "agents", "PC editor gets no agents messages: {m}");
        assert!(!m.to_string().contains(&card), "{m}");
    }
    // Answering from the PC editor is ignored: the request stays pending.
    say(&mut pc, json!({"t":"agent_decision","req_id":card,"allow":true})).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!hook.is_finished(), "still waiting for a device");
    assert_eq!(h.state.agents.badge(), 1);
    // A device can still answer.
    say(&mut tab, json!({"t":"agent_decision","req_id":card,"allow":false})).await;
    tokio::time::timeout(Duration::from_secs(3), hook).await.expect("device answer ends the wait").unwrap();
}

#[tokio::test]
async fn pairing_and_unpairing_refresh_the_device_picker() {
    let (_d, h) = host().await;
    let mut pc = pc_editor(&h, None).await.unwrap();
    let s = expect(&mut pc, "snapshot", 3).await;
    assert_eq!(s["devices"], json!([]));
    let lan_host = format!("127.0.0.1:{}", h.lan.port());
    let body = json!({"code": h.pair_code, "name": "Phone"}).to_string();
    let (status, resp) = raw(h.lan, "POST", &lan_host, "/api/pair", &body).await;
    assert_eq!(status, 200, "{resp}");
    let token: Value = serde_json::from_str(resp.split("\r\n\r\n").nth(1).unwrap()).unwrap();
    let token = token["token"].as_str().unwrap().to_string();
    snapshot_where(&mut pc, |s| s["devices"] == json!([{"name":"Phone","viewport":null}])).await;
    // Viewing it, then it is unpaired: the picker drops it and the view goes back to shared.
    say(&mut pc, json!({"t":"as_device","name":"Phone"})).await;
    snapshot_where(&mut pc, |s| s["device_name"] == "Phone").await;
    let (status, _) = raw(h.lan, "POST", &lan_host, &format!("/api/unpair?token={token}"), "").await;
    assert_eq!(status, 204);
    let s = snapshot_where(&mut pc, |s| s["devices"] == json!([])).await;
    assert_eq!(s["device_name"], "", "an unpaired device can't be viewed as");
}
