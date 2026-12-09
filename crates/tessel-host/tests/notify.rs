//! The notify role (`/ws?role=notify`): the Android app's background service. Gets permission
//! requests only, may only answer them.
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tessel_host::app::{ClientHandler, Session};
use tessel_host::server::{spawn_test, TestHost};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_tungstenite::{tungstenite::Message, MaybeTlsStream, WebSocketStream};

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

const GLOBAL: &str = "[devices.default]\nstart_profile = \"home\"\n";
const HOME: &str = r#"name = "Home"
grid = { cols = 2, rows = 1 }

[[tile]]
pos = [0, 0]
label = "Go"
on.tap = { hotkey = "ctrl+a" }
"#;

fn write_cfg(dir: &Path) {
    std::fs::create_dir_all(dir.join("profiles")).unwrap();
    std::fs::write(dir.join("tessel.toml"), GLOBAL).unwrap();
    std::fs::write(dir.join("profiles/home.toml"), HOME).unwrap();
}

async fn host() -> (tempfile::TempDir, TestHost) {
    let dir = tempfile::tempdir().unwrap();
    write_cfg(dir.path());
    let h = spawn_test(dir.path()).await;
    (dir, h)
}

#[derive(Default)]
struct Recorder(Mutex<Vec<String>>);
impl ClientHandler for Recorder {
    fn action(&self, _s: &Session, tile: &str, _a: tessel_core::config::Action) {
        self.0.lock().unwrap().push(tile.to_string());
    }
}

fn perm(tool: &str, input: Value) -> String {
    json!({
        "session_id": "s1",
        "cwd": "C:\\code\\myproj",
        "hook_event_name": "PermissionRequest",
        "tool_name": tool,
        "tool_input": input,
    })
    .to_string()
}

/// POST to the loopback listener; returns (status, body).
async fn post(port: u16, path: &str, body: &str) -> (u16, String) {
    let mut s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let req = format!(
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    s.write_all(req.as_bytes()).await.unwrap();
    let mut buf = String::new();
    s.read_to_string(&mut buf).await.unwrap();
    let code = buf.split_whitespace().nth(1).unwrap().parse().unwrap();
    let body = buf.split_once("\r\n\r\n").map(|(_, b)| b.to_string()).unwrap_or_default();
    (code, body)
}

/// Raw HTTP GET with WebSocket upgrade headers; returns the status code.
async fn upgrade_status(h: &TestHost, path: &str) -> u16 {
    let mut s = TcpStream::connect(h.lan).await.unwrap();
    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: {}\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n",
        h.lan
    );
    s.write_all(req.as_bytes()).await.unwrap();
    let mut buf = vec![0u8; 512];
    let n = tokio::time::timeout(Duration::from_secs(3), s.read(&mut buf)).await.unwrap().unwrap();
    String::from_utf8_lossy(&buf[..n]).split_whitespace().nth(1).unwrap().parse().unwrap()
}

async fn connect(h: &TestHost, token: &str, role: Option<&str>) -> Ws {
    // Notify connections in these tests can show notifications unless a test says otherwise.
    let q = role.map(|r| if r == "notify" { format!("&role={r}&can_show=1") } else { format!("&role={r}") }).unwrap_or_default();
    tokio_tungstenite::connect_async(format!("ws://{}/ws?token={token}{q}", h.lan)).await.unwrap().0
}

/// Next text message within `ms`, or `None`.
async fn next_json(ws: &mut Ws, ms: u64) -> Option<Value> {
    let deadline = tokio::time::Instant::now() + Duration::from_millis(ms);
    loop {
        match tokio::time::timeout_at(deadline, ws.next()).await {
            Ok(Some(Ok(Message::Text(t)))) => return Some(serde_json::from_str(t.as_str()).unwrap()),
            Ok(Some(Ok(_))) => continue,
            _ => return None,
        }
    }
}

/// Next message of type `t` (skipping others) matching `pred`.
async fn expect(ws: &mut Ws, t: &str, pred: impl Fn(&Value) -> bool) -> Value {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let left = deadline.saturating_duration_since(tokio::time::Instant::now()).as_millis() as u64;
        let v = next_json(ws, left.max(1)).await.unwrap_or_else(|| panic!("no `{t}` message"));
        if v["t"] == t && pred(&v) {
            return v;
        }
    }
}

fn pending_len(v: &Value) -> usize {
    v["pending"].as_array().map(Vec::len).unwrap_or(usize::MAX)
}

async fn say(ws: &mut Ws, v: Value) {
    ws.send(Message::Text(v.to_string().into())).await.unwrap();
}

async fn wait_live(h: &TestHost, n: usize) {
    for _ in 0..200 {
        if h.state.live_session_count() == n {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(h.state.live_session_count(), n);
}

#[tokio::test]
async fn notify_requires_a_valid_token_and_known_role() {
    let (_d, h) = host().await;
    let (_, token) = h.state.devices.add("Tab").unwrap();
    assert_eq!(upgrade_status(&h, "/ws?role=notify").await, 401);
    assert_eq!(upgrade_status(&h, "/ws?token=bogus&role=notify").await, 401);
    assert_eq!(upgrade_status(&h, &format!("/ws?token={token}&role=boss")).await, 400);
    assert_eq!(upgrade_status(&h, &format!("/ws?token={token}&role=notify")).await, 101);
}

#[tokio::test]
async fn notify_gets_only_permissions_and_its_decision_resolves_the_hook() {
    let (_d, h) = host().await;
    let (_, token) = h.state.devices.add("Tab").unwrap();
    let mut n = connect(&h, &token, Some("notify")).await;
    let first = next_json(&mut n, 2000).await.expect("greeting");
    assert_eq!(first, json!({"t":"permissions","pending":[]}));
    wait_live(&h, 1).await;

    // Only the notify session is connected: the request still waits for it.
    let port = h.lo.port();
    let req = tokio::spawn(async move { post(port, "/hooks/permission", &perm("Bash", json!({"command":"cargo test --workspace"}))).await });
    let v = expect(&mut n, "permissions", |v| pending_len(v) == 1).await;
    let p = &v["pending"][0];
    assert_eq!((p["tool"].as_str(), p["summary"].as_str(), p["needs_hold"].as_bool()), (Some("Bash"), Some("cargo test --workspace"), Some(true)));
    let id = p["req_id"].as_str().unwrap().to_string();

    say(&mut n, json!({"t":"agent_decision","req_id":id,"allow":false})).await;
    let (code, resp) = req.await.unwrap();
    assert_eq!(code, 200);
    assert_eq!(serde_json::from_str::<Value>(&resp).unwrap(), json!({"decision":"deny"}));
    // Resolution: the list empties, so the notification can be cancelled.
    expect(&mut n, "permissions", |v| pending_len(v) == 0).await;
    // Nothing but `permissions` ever arrives (no snapshot, agents, haptic or banner).
    h.state.banner_all("info", "hello");
    while let Some(v) = next_json(&mut n, 300).await {
        assert_eq!(v["t"], "permissions", "notify got {v}");
    }
}

#[tokio::test]
async fn notify_allow_works_for_tap_tools_and_is_refused_for_hold_tools() {
    let (_d, h) = host().await;
    let (_, token) = h.state.devices.add("Tab").unwrap();
    let mut n = connect(&h, &token, Some("notify")).await;
    expect(&mut n, "permissions", |_| true).await;
    wait_live(&h, 1).await;
    let port = h.lo.port();

    let read = tokio::spawn(async move { post(port, "/hooks/permission", &perm("Read", json!({"file_path":"a.txt"}))).await });
    let v = expect(&mut n, "permissions", |v| pending_len(v) == 1).await;
    let id = v["pending"][0]["req_id"].as_str().unwrap().to_string();
    say(&mut n, json!({"t":"agent_decision","req_id":id,"allow":true})).await;
    assert_eq!(serde_json::from_str::<Value>(&read.await.unwrap().1).unwrap(), json!({"decision":"allow"}));
    expect(&mut n, "permissions", |v| pending_len(v) == 0).await;

    let bash = tokio::spawn(async move { post(port, "/hooks/permission", &perm("Bash", json!({"command":"rm -rf x"}))).await });
    let v = expect(&mut n, "permissions", |v| pending_len(v) == 1).await;
    let id = v["pending"][0]["req_id"].as_str().unwrap().to_string();
    say(&mut n, json!({"t":"agent_decision","req_id":id,"allow":true})).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(h.state.agents.waiting().len(), 1, "allow on a hold tool from the notification is refused");
    assert!(!bash.is_finished());
    say(&mut n, json!({"t":"agent_decision","req_id":id,"allow":false})).await;
    assert_eq!(serde_json::from_str::<Value>(&bash.await.unwrap().1).unwrap(), json!({"decision":"deny"}));
}

#[tokio::test]
async fn notify_presses_and_edits_are_refused() {
    let (_d, h) = host().await;
    let rec = Arc::new(Recorder::default());
    h.state.set_handler(rec.clone());
    let (_, token) = h.state.devices.add("Tab").unwrap();
    let mut n = connect(&h, &token, Some("notify")).await;
    expect(&mut n, "permissions", |_| true).await;
    let rev = h.state.rev();
    say(&mut n, json!({"t":"press","tile":"home/0,0","kind":"tap"})).await;
    say(&mut n, json!({"t":"edit","rev":rev,"op":{"op":"set_theme","scope":"device","preset":"moss","patch":{}}})).await;
    say(&mut n, json!({"t":"undo"})).await;
    say(&mut n, json!({"t":"nav","cmd":{"profile":"home"}})).await;
    while let Some(v) = next_json(&mut n, 400).await {
        assert_eq!(v["t"], "permissions", "notify got {v}");
    }
    assert!(rec.0.lock().unwrap().is_empty(), "press from notify ran an action");
    assert_eq!(h.state.rev(), rev, "edit from notify changed the config");

    // Control: the same press from the deck role runs.
    let mut d = connect(&h, &token, None).await;
    expect(&mut d, "snapshot", |_| true).await;
    say(&mut d, json!({"t":"press","tile":"home/0,0","kind":"tap"})).await;
    for _ in 0..100 {
        if !rec.0.lock().unwrap().is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(*rec.0.lock().unwrap(), vec!["home/0,0".to_string()]);
}

#[tokio::test]
async fn deck_and_notify_from_the_same_device_both_work() {
    let (_d, h) = host().await;
    let (_, token) = h.state.devices.add("Tab").unwrap();
    let mut d = connect(&h, &token, None).await;
    expect(&mut d, "snapshot", |_| true).await;
    let mut n = connect(&h, &token, Some("notify")).await;
    expect(&mut n, "permissions", |_| true).await;
    wait_live(&h, 2).await;
    let port = h.lo.port();

    // Both see the request; the deck answers, the notify list empties.
    let req = tokio::spawn(async move { post(port, "/hooks/permission", &perm("Bash", json!({"command":"ls"}))).await });
    let v = expect(&mut n, "permissions", |v| pending_len(v) == 1).await;
    let a = expect(&mut d, "agents", |v| pending_len(v) == 1).await;
    assert_eq!(a["pending"][0]["req_id"], v["pending"][0]["req_id"]);
    let id = v["pending"][0]["req_id"].as_str().unwrap().to_string();
    say(&mut d, json!({"t":"agent_decision","req_id":id,"allow":true})).await;
    assert_eq!(serde_json::from_str::<Value>(&req.await.unwrap().1).unwrap(), json!({"decision":"allow"}));
    expect(&mut n, "permissions", |v| pending_len(v) == 0).await;

    // The deck leaves (screen locked): the notify session alone still holds the request.
    d.close(None).await.unwrap();
    wait_live(&h, 1).await;
    let req = tokio::spawn(async move { post(port, "/hooks/permission", &perm("Bash", json!({"command":"ls"}))).await });
    let v = expect(&mut n, "permissions", |v| pending_len(v) == 1).await;
    let id = v["pending"][0]["req_id"].as_str().unwrap().to_string();
    say(&mut n, json!({"t":"agent_decision","req_id":id,"allow":false})).await;
    assert_eq!(serde_json::from_str::<Value>(&req.await.unwrap().1).unwrap(), json!({"decision":"deny"}));
}

#[tokio::test]
async fn unpair_closes_the_notify_session() {
    let (_d, h) = host().await;
    let (id, token) = h.state.devices.add("Tab").unwrap();
    let mut n = connect(&h, &token, Some("notify")).await;
    expect(&mut n, "permissions", |_| true).await;
    h.state.unpair(&id).unwrap();
    let end = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            match n.next().await {
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                _ => {}
            }
        }
    })
    .await;
    assert!(end.is_ok(), "notify session not closed on unpair");
    assert_eq!(upgrade_status(&h, &format!("/ws?token={token}&role=notify")).await, 401);
}

#[tokio::test]
async fn hook_timeout_clears_the_notify_list() {
    // A request that is never answered: `abandon_all` (the last device leaving) is the quick path
    // to the same "no longer waiting" change a timeout makes.
    let (_d, h) = host().await;
    let (_, token) = h.state.devices.add("Tab").unwrap();
    let mut n = connect(&h, &token, Some("notify")).await;
    expect(&mut n, "permissions", |_| true).await;
    wait_live(&h, 1).await;
    let port = h.lo.port();
    let req = tokio::spawn(async move { post(port, "/hooks/permission", &perm("Bash", json!({"command":"ls"}))).await });
    expect(&mut n, "permissions", |v| pending_len(v) == 1).await;
    h.state.agents.abandon_all();
    expect(&mut n, "permissions", |v| pending_len(v) == 0).await;
    assert_eq!(serde_json::from_str::<Value>(&req.await.unwrap().1).unwrap(), json!({"decision":"none"}));
}

#[tokio::test]
async fn silent_notify_session_counts_for_three_deck_windows() {
    use tessel_host::app::Liveness;
    let (_d, h) = host().await;
    *h.state.liveness.write().unwrap() = Liveness { ping_every: Duration::from_millis(50), stale_after: Duration::from_millis(200) };
    let (_, token) = h.state.devices.add("Tab").unwrap();
    let mut n = connect(&h, &token, Some("notify")).await;
    expect(&mut n, "permissions", |_| true).await;
    // Never read again: no pongs. A deck session would be stale after 200 ms; notify gets 600 ms.
    tokio::time::sleep(Duration::from_millis(350)).await;
    assert_eq!(h.state.live_session_count(), 1, "still live inside the longer notify window");
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(h.state.live_session_count(), 0, "stale after the notify window");
}

#[tokio::test]
async fn notify_that_cannot_show_is_not_a_live_device() {
    let (_d, h) = host().await;
    let (_, token) = h.state.devices.add("Tab").unwrap();
    // Connected without `can_show` (notifications denied): requests fall back at once.
    let (mut n, _) = tokio_tungstenite::connect_async(format!("ws://{}/ws?token={token}&role=notify", h.lan)).await.unwrap();
    expect(&mut n, "permissions", |_| true).await;
    assert_eq!(h.state.live_session_count(), 0);
    let start = std::time::Instant::now();
    let (_, resp) = post(h.lo.port(), "/hooks/permission", &perm("Bash", json!({"command":"ls"}))).await;
    assert_eq!(serde_json::from_str::<Value>(&resp).unwrap(), json!({"decision":"none"}));
    assert!(start.elapsed() < Duration::from_millis(500));
    // It reports it can show now: it counts and holds the next request.
    say(&mut n, json!({"t":"notify_state","can_show":true})).await;
    wait_live(&h, 1).await;
    let port = h.lo.port();
    let req = tokio::spawn(async move { post(port, "/hooks/permission", &perm("Bash", json!({"command":"ls"}))).await });
    let v = expect(&mut n, "permissions", |v| pending_len(v) == 1).await;
    let id = v["pending"][0]["req_id"].as_str().unwrap().to_string();
    say(&mut n, json!({"t":"agent_decision","req_id":id,"allow":false})).await;
    assert_eq!(serde_json::from_str::<Value>(&req.await.unwrap().1).unwrap(), json!({"decision":"deny"}));
}

#[tokio::test]
async fn notify_losing_the_ability_to_show_releases_waiting_hooks() {
    let (_d, h) = host().await;
    let (_, token) = h.state.devices.add("Tab").unwrap();
    let mut n = connect(&h, &token, Some("notify")).await;
    expect(&mut n, "permissions", |_| true).await;
    wait_live(&h, 1).await;
    let port = h.lo.port();
    let start = std::time::Instant::now();
    let req = tokio::spawn(async move { post(port, "/hooks/permission", &perm("Bash", json!({"command":"ls"}))).await });
    expect(&mut n, "permissions", |v| pending_len(v) == 1).await;
    // The user blocked the channel: the hook gets "none" now, not after 20 s.
    say(&mut n, json!({"t":"notify_state","can_show":false})).await;
    assert_eq!(serde_json::from_str::<Value>(&req.await.unwrap().1).unwrap(), json!({"decision":"none"}));
    assert!(start.elapsed() < Duration::from_secs(3));
    assert_eq!(h.state.live_session_count(), 0);
}

#[tokio::test]
async fn notify_ping_gets_pong() {
    let (_d, h) = host().await;
    let (_, token) = h.state.devices.add("Tab").unwrap();
    let mut n = connect(&h, &token, Some("notify")).await;
    expect(&mut n, "permissions", |_| true).await;
    say(&mut n, json!({"t":"ping"})).await;
    expect(&mut n, "pong", |_| true).await;
}
