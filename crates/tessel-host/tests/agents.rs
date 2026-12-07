use futures_util::StreamExt;
use serde_json::{json, Value};
use std::time::Duration;
use tessel_host::agents::{Agents, AlreadyAnswered, Decision, PendingState, SessionState};
use tessel_host::app::Liveness;
use tessel_host::install_hooks;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::time::Instant;
use tokio_tungstenite::tungstenite::Message;

const T: Duration = Duration::from_secs(20);

fn perm(session: &str, tool: &str, input: Value) -> Value {
    json!({
        "session_id": session,
        "cwd": "C:\\code\\myproj",
        "hook_event_name": "PermissionRequest",
        "tool_name": tool,
        "tool_input": input,
    })
}

fn status(session: &str, event: &str, extra: Value) -> Value {
    let mut v = json!({"session_id": session, "cwd": "/home/me/proj-x", "hook_event_name": event});
    if let (Some(o), Some(e)) = (v.as_object_mut(), extra.as_object()) {
        o.extend(e.clone());
    }
    v
}

/// Yield until a pending card exists; returns its req_id.
async fn wait_card(a: &Agents) -> String {
    for _ in 0..1000 {
        if let Some(p) = a.pending().first() {
            return p.req_id.clone();
        }
        tokio::task::yield_now().await;
    }
    panic!("no pending card");
}

#[tokio::test]
async fn no_device_returns_none_immediately() {
    let a = Agents::new();
    let start = std::time::Instant::now();
    let d = a.request(perm("s1", "Bash", json!({"command":"ls"})), T, 0).await;
    assert_eq!(d, Decision::None);
    assert!(start.elapsed() < Duration::from_millis(50));
    assert!(a.pending().is_empty());
}

#[tokio::test]
async fn allow_from_device_returns_allow() {
    let a = Agents::new();
    let h = tokio::spawn({
        let a = a.clone();
        async move { a.request(perm("s1", "Bash", json!({"command":"cargo test"})), T, 1).await }
    });
    let id = wait_card(&a).await;
    let card = a.pending()[0].clone();
    assert_eq!(card.session_id, "s1");
    assert_eq!(card.project, "myproj");
    assert_eq!(card.tool, "Bash");
    assert_eq!(card.summary, "cargo test");
    assert_eq!(card.state, PendingState::Pending);
    assert_eq!(a.badge(), 1);
    a.decide(&id, true, "phone").unwrap();
    assert_eq!(h.await.unwrap(), Decision::Allow);
    assert!(a.pending().is_empty());
    assert_eq!(a.badge(), 0);
}

#[tokio::test]
async fn deny_from_device_returns_deny() {
    let a = Agents::new();
    let h = tokio::spawn({
        let a = a.clone();
        async move { a.request(perm("s1", "Read", json!({"file_path":"a.txt"})), T, 2).await }
    });
    let id = wait_card(&a).await;
    a.decide(&id, false, "phone").unwrap();
    assert_eq!(h.await.unwrap(), Decision::Deny);
}

#[tokio::test(start_paused = true)]
async fn timeout_returns_none_after_20s() {
    let a = Agents::new();
    let start = Instant::now();
    let h = tokio::spawn({
        let a = a.clone();
        async move { a.request(perm("s1", "Bash", json!({"command":"ls"})), T, 1).await }
    });
    wait_card(&a).await;
    tokio::time::advance(Duration::from_millis(19_900)).await;
    for _ in 0..10 {
        tokio::task::yield_now().await;
    }
    assert!(!h.is_finished(), "answered before 20 s");
    assert_eq!(h.await.unwrap(), Decision::None);
    assert!(start.elapsed() >= T);
    let cards = a.pending();
    assert_eq!(cards.len(), 1, "timed-out card stays visible");
    assert_eq!(cards[0].state, PendingState::TimedOut);
    assert_eq!(a.badge(), 0, "timed-out cards don't count as pending");
}

#[tokio::test]
async fn second_answer_already_answered() {
    let a = Agents::new();
    let h = tokio::spawn({
        let a = a.clone();
        async move { a.request(perm("s1", "Bash", json!({"command":"ls"})), T, 2).await }
    });
    let id = wait_card(&a).await;
    a.decide(&id, true, "phone").unwrap();
    assert_eq!(a.decide(&id, false, "tablet"), Err(AlreadyAnswered));
    assert_eq!(h.await.unwrap(), Decision::Allow);
    assert_eq!(a.decide("nope", true, "phone"), Err(AlreadyAnswered));
}

#[tokio::test(start_paused = true)]
async fn late_answer_after_timeout_ignored() {
    let a = Agents::new();
    let h = tokio::spawn({
        let a = a.clone();
        async move { a.request(perm("s1", "Bash", json!({"command":"ls"})), T, 1).await }
    });
    let id = wait_card(&a).await;
    assert_eq!(h.await.unwrap(), Decision::None);
    assert_eq!(a.decide(&id, true, "phone"), Err(AlreadyAnswered));
    assert_eq!(a.pending()[0].state, PendingState::TimedOut);
}

#[tokio::test]
async fn bash_needs_hold_read_does_not() {
    let a = Agents::new();
    for (tool, input, hold, summary) in [
        ("Bash", json!({"command":"rm -rf x"}), true, "rm -rf x"),
        ("Read", json!({"file_path":"C:\\a.txt"}), false, "C:\\a.txt"),
        ("Edit", json!({"file_path":"b.rs","old_string":"x"}), false, "b.rs"),
        ("WebFetch", json!({"url":"https://x"}), false, r#"{"url":"https://x"}"#),
        ("mcp__thing__do", json!({"a":1}), true, r#"{"a":1}"#),
    ] {
        let h = tokio::spawn({
            let a = a.clone();
            async move { a.request(perm("s1", tool, input), T, 1).await }
        });
        let id = wait_card(&a).await;
        let card = a.pending()[0].clone();
        assert_eq!(card.needs_hold, hold, "{tool}");
        assert_eq!(card.summary, summary, "{tool}");
        a.decide(&id, false, "phone").unwrap();
        h.await.unwrap();
    }
}

#[tokio::test]
async fn long_summary_sets_truncated() {
    let a = Agents::new();
    let big = "é".repeat(5000);
    let h = tokio::spawn({
        let a = a.clone();
        async move { a.request(perm("s1", "Other", json!({ "x": big })), T, 1).await }
    });
    let id = wait_card(&a).await;
    assert_eq!(a.pending()[0].summary.chars().count(), 4000);
    assert!(a.pending()[0].truncated);
    a.decide(&id, false, "phone").unwrap();
    h.await.unwrap();
}

#[tokio::test]
async fn short_summary_not_truncated() {
    let a = Agents::new();
    let h = tokio::spawn({
        let a = a.clone();
        async move { a.request(perm("s1", "Bash", json!({"command":"x".repeat(3000)})), T, 1).await }
    });
    let id = wait_card(&a).await;
    assert_eq!(a.pending()[0].summary.chars().count(), 3000);
    assert!(!a.pending()[0].truncated);
    a.decide(&id, false, "phone").unwrap();
    h.await.unwrap();
}

#[tokio::test]
async fn status_events_update_session_state() {
    let a = Agents::new();
    let state = |a: &Agents| a.sessions().into_iter().find(|s| s.id == "s1").map(|s| s.state);
    a.status(&status("s1", "SessionStart", json!({})));
    let s = a.sessions()[0].clone();
    assert_eq!(s.project, "proj-x");
    assert_eq!(s.state, SessionState::Idle);
    a.status(&status("s1", "UserPromptSubmit", json!({})));
    assert_eq!(state(&a), Some(SessionState::Thinking));
    a.status(&status("s1", "PreToolUse", json!({"tool_name":"Bash"})));
    assert_eq!(state(&a), Some(SessionState::Tool("Bash".into())));
    assert_eq!(a.sessions()[0].last_tool.as_deref(), Some("Bash"));
    a.status(&status("s1", "PostToolUse", json!({"tool_name":"Bash"})));
    assert_eq!(state(&a), Some(SessionState::Thinking));
    a.status(&status("s1", "PostToolUseFailure", json!({"tool_name":"Bash"})));
    assert_eq!(state(&a), Some(SessionState::Thinking));
    a.status(&status("s1", "Notification", json!({})));
    assert_eq!(state(&a), Some(SessionState::Waiting));
    a.status(&status("s1", "Stop", json!({})));
    assert_eq!(state(&a), Some(SessionState::Idle));
    a.status(&status("s1", "SessionEnd", json!({})));
    assert_eq!(state(&a), Some(SessionState::Done));
    // An unknown session first seen mid-flight is created.
    a.status(&status("s2", "PreToolUse", json!({"tool_name":"Read"})));
    assert_eq!(a.sessions().len(), 2);
}

#[tokio::test(start_paused = true)]
async fn done_session_removed_after_60s() {
    let a = Agents::new();
    a.status(&status("s1", "SessionEnd", json!({})));
    tokio::time::sleep(Duration::from_secs(59)).await;
    assert_eq!(a.sessions().len(), 1);
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(a.sessions().is_empty());
}

#[tokio::test(start_paused = true)]
async fn status_event_clears_timed_out_card() {
    let a = Agents::new();
    let h = tokio::spawn({
        let a = a.clone();
        async move { a.request(perm("s1", "Bash", json!({"command":"ls"})), T, 1).await }
    });
    wait_card(&a).await;
    h.await.unwrap();
    a.status(&status("s2", "Stop", json!({})));
    assert_eq!(a.pending().len(), 1, "other session's event leaves card");
    a.status(&status("s1", "PostToolUse", json!({"tool_name":"Bash"})));
    assert!(a.pending().is_empty());
}

#[tokio::test]
async fn status_event_does_not_cancel_pending_card() {
    let a = Agents::new();
    let h = tokio::spawn({
        let a = a.clone();
        async move { a.request(perm("s1", "WebFetch", json!({"url":"https://x"})), T, 1).await }
    });
    let id = wait_card(&a).await;
    a.status(&status("s1", "PreToolUse", json!({"tool_name":"Grep"})));
    a.status(&status("s1", "SubagentStart", json!({})));
    a.status(&status("s1", "PostToolUse", json!({"tool_name":"Grep"})));
    let cards = a.pending();
    assert_eq!(cards.len(), 1, "pending card survives same-session status events");
    assert_eq!(cards[0].state, PendingState::Pending);
    assert!(!h.is_finished());
    a.decide(&id, true, "phone").unwrap();
    assert_eq!(h.await.unwrap(), Decision::Allow);
}

#[tokio::test(start_paused = true)]
async fn done_session_removal_drops_its_cards() {
    let a = Agents::new();
    let h = tokio::spawn({
        let a = a.clone();
        async move { a.request(perm("s1", "Bash", json!({"command":"ls"})), T, 1).await }
    });
    wait_card(&a).await;
    a.status(&status("s1", "SessionEnd", json!({})));
    assert_eq!(a.pending()[0].state, PendingState::Pending);
    h.abort(); // hook process went away after the session ended: card times out, no event follows
    let _ = h.await;
    assert_eq!(a.pending()[0].state, PendingState::TimedOut);
    tokio::time::sleep(Duration::from_secs(61)).await;
    assert!(a.sessions().is_empty());
    assert!(a.pending().is_empty());
}

#[tokio::test]
async fn abandon_all_times_out_waiters() {
    let a = Agents::new();
    let h = tokio::spawn({
        let a = a.clone();
        async move { a.request(perm("s1", "Bash", json!({"command":"ls"})), T, 1).await }
    });
    wait_card(&a).await;
    a.abandon_all();
    assert_eq!(h.await.unwrap(), Decision::None);
    assert_eq!(a.pending()[0].state, PendingState::TimedOut);
}

#[tokio::test]
async fn dropped_request_marks_card_timed_out() {
    let a = Agents::new();
    let h = tokio::spawn({
        let a = a.clone();
        async move { a.request(perm("s1", "Bash", json!({"command":"ls"})), T, 1).await }
    });
    let id = wait_card(&a).await;
    h.abort();
    let _ = h.await;
    assert_eq!(a.pending()[0].state, PendingState::TimedOut);
    assert_eq!(a.decide(&id, true, "phone"), Err(AlreadyAnswered));
}

// ---- over the wire: loopback routes + WS device ----

async fn post(port: u16, path: &str, body: &str) -> (u16, String) {
    let mut s = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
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

type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

type Pred = Box<dyn Fn(&Value) -> bool>;

/// Read frames until every predicate has matched one (in any order: snapshots are pushed by the
/// session loop and may overtake queued frames). Returns the matching frames in predicate order.
async fn expect_all(ws: &mut Ws, preds: Vec<Pred>) -> Vec<Value> {
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut got: Vec<Option<Value>> = vec![None; preds.len()];
    while got.iter().any(Option::is_none) {
        let m = tokio::time::timeout_at(deadline, ws.next()).await.expect("timed out waiting for message");
        if let Some(Ok(Message::Text(t))) = m {
            let v: Value = serde_json::from_str(t.as_str()).unwrap();
            if let Some(i) = (0..preds.len()).find(|&i| got[i].is_none() && preds[i](&v)) {
                got[i] = Some(v);
            }
        }
    }
    got.into_iter().map(Option::unwrap).collect()
}

fn is(t: &'static str) -> Pred {
    Box::new(move |v| v["t"] == t)
}

fn badge(n: u64) -> Pred {
    Box::new(move |v| v["t"] == "snapshot" && v["agents_badge"] == n)
}

#[tokio::test]
async fn loopback_permission_round_trip() {
    use futures_util::SinkExt;
    let dir = tempfile::tempdir().unwrap();
    let h = tessel_host::server::spawn_test(dir.path()).await;
    let port = h.lo.port();
    // No device: none at once.
    let body = perm("s1", "Bash", json!({"command":"ls"})).to_string();
    let (code, resp) = post(port, "/hooks/permission", &body).await;
    assert_eq!(code, 200);
    assert_eq!(serde_json::from_str::<Value>(&resp).unwrap(), json!({"decision":"none"}));
    // Status event: 204, session listed.
    let (code, _) = post(port, "/hooks/status", &status("s1", "UserPromptSubmit", json!({})).to_string()).await;
    assert_eq!(code, 204);

    let (_, token) = h.state.devices.add("phone").unwrap();
    let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://{}/ws?token={token}", h.lan)).await.unwrap();
    let got = expect_all(&mut ws, vec![is("agents"), is("snapshot")]).await;
    assert_eq!(got[0]["sessions"][0]["state"], "thinking");
    assert_eq!(got[0]["sessions"][0]["project"], "proj-x");

    let req = tokio::spawn(async move { post(port, "/hooks/permission", &body).await });
    let has_card: Pred = Box::new(|v| v["t"] == "agents" && v["pending"].as_array().is_some_and(|p| !p.is_empty()));
    let attention: Pred = Box::new(|v| v["t"] == "haptic" && v["pattern"] == "attention");
    let got = expect_all(&mut ws, vec![has_card, attention, badge(1)]).await;
    let p = &got[0]["pending"][0];
    assert_eq!(p["tool"], "Bash");
    assert_eq!(p["summary"], "ls");
    assert_eq!(p["needs_hold"], true);
    assert_eq!(p["state"], "pending");
    assert!(p["expires_at_ms"].as_u64().unwrap() > 0);

    let id = p["req_id"].as_str().unwrap().to_string();
    ws.send(Message::Text(json!({"t":"agent_decision","req_id":id,"allow":false}).to_string().into())).await.unwrap();
    let (code, resp) = req.await.unwrap();
    assert_eq!(code, 200);
    assert_eq!(serde_json::from_str::<Value>(&resp).unwrap(), json!({"decision":"deny"}));
    let cleared: Pred = Box::new(|v| v["t"] == "agents" && v["pending"].as_array().is_some_and(|p| p.is_empty()));
    expect_all(&mut ws, vec![cleared, badge(0)]).await;
}

const FAST: Liveness = Liveness { ping_every: Duration::from_millis(50), stale_after: Duration::from_millis(250) };

/// Connect a device and drain its first frames, then return the socket (unread from here on).
async fn connect_device(h: &tessel_host::server::TestHost, name: &str) -> Ws {
    let (_, token) = h.state.devices.add(name).unwrap();
    let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://{}/ws?token={token}", h.lan)).await.unwrap();
    expect_all(&mut ws, vec![is("agents"), is("snapshot")]).await;
    ws
}

#[tokio::test]
async fn stale_session_not_counted() {
    let dir = tempfile::tempdir().unwrap();
    let h = tessel_host::server::spawn_test(dir.path()).await;
    *h.state.liveness.write().unwrap() = FAST;
    let _ws = connect_device(&h, "phone").await; // never read again: no pongs
    assert_eq!(h.state.live_session_count(), 1);
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(h.state.live_session_count(), 0);
    let start = std::time::Instant::now();
    let body = perm("s1", "Bash", json!({"command":"ls"})).to_string();
    let (code, resp) = post(h.lo.port(), "/hooks/permission", &body).await;
    assert_eq!(code, 200);
    assert_eq!(serde_json::from_str::<Value>(&resp).unwrap(), json!({"decision":"none"}));
    assert!(start.elapsed() < Duration::from_secs(1));
    assert!(h.state.agents.pending().is_empty());
}

#[tokio::test]
async fn stale_session_closed() {
    let dir = tempfile::tempdir().unwrap();
    let h = tessel_host::server::spawn_test(dir.path()).await;
    *h.state.liveness.write().unwrap() = FAST;
    let _dead = connect_device(&h, "dead").await;
    let mut alive = connect_device(&h, "alive").await;
    // The live client keeps reading, so its stack answers pings.
    let reader = tokio::spawn(async move { while let Some(Ok(_)) = alive.next().await {} });
    tokio::time::sleep(Duration::from_millis(800)).await;
    let names: Vec<String> = h.state.sessions.lock().unwrap().values().map(|s| s.device.0.clone()).collect();
    assert_eq!(names.len(), 1, "silent session closed and removed");
    assert_eq!(h.state.live_session_count(), 1);
    assert_eq!(h.state.devices.name_of(&tessel_host::devices::DeviceId(names[0].clone())).as_deref(), Some("alive"));
    reader.abort();
}

#[tokio::test]
async fn closed_session_permission_returns_none_fast() {
    let dir = tempfile::tempdir().unwrap();
    let h = tessel_host::server::spawn_test(dir.path()).await;
    let mut ws = connect_device(&h, "phone").await;
    assert_eq!(h.state.live_session_count(), 1);
    ws.close(None).await.unwrap(); // what a hidden tab does
    for _ in 0..100 {
        if h.state.live_session_count() == 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(h.state.live_session_count(), 0);
    let start = std::time::Instant::now();
    let body = perm("s1", "Bash", json!({"command":"ls"})).to_string();
    let (_, resp) = post(h.lo.port(), "/hooks/permission", &body).await;
    assert_eq!(serde_json::from_str::<Value>(&resp).unwrap(), json!({"decision":"none"}));
    assert!(start.elapsed() < Duration::from_millis(500));
}

#[tokio::test]
async fn last_device_leaving_releases_waiting_hooks() {
    let dir = tempfile::tempdir().unwrap();
    let h = tessel_host::server::spawn_test(dir.path()).await;
    *h.state.liveness.write().unwrap() = FAST;
    let ws = connect_device(&h, "phone").await;
    let port = h.lo.port();
    let body = perm("s1", "Bash", json!({"command":"ls"})).to_string();
    let start = std::time::Instant::now();
    let req = tokio::spawn(async move { post(port, "/hooks/permission", &body).await });
    for _ in 0..100 {
        if !h.state.agents.pending().is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(h.state.agents.pending().len(), 1);
    drop(ws); // device goes silent (no close frame read by us; server sees EOF or staleness)
    let (_, resp) = req.await.unwrap();
    assert_eq!(serde_json::from_str::<Value>(&resp).unwrap(), json!({"decision":"none"}));
    assert!(start.elapsed() < Duration::from_secs(3), "released well before the 20 s timeout");
}

#[test]
fn merge_is_idempotent_and_backs_up() {
    let dir = tempfile::tempdir().unwrap();
    let settings = dir.path().join("settings.json");
    let original = json!({
        "model": "opus",
        "hooks": {
            "Stop": [{"matcher": "*", "hooks": [{"type":"command","command":"say done"}]}]
        }
    });
    std::fs::write(&settings, serde_json::to_string_pretty(&original).unwrap()).unwrap();
    let exe = std::path::Path::new("C:\\Program Files\\Tessel\\tessel-hook.exe");

    install_hooks::install(&settings, exe).unwrap();
    let backups = || {
        std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().starts_with("settings.json.tessel-bak-"))
            .count()
    };
    assert_eq!(backups(), 1);
    let bak = std::fs::read_dir(dir.path())
        .unwrap()
        .filter_map(|e| e.ok())
        .find(|e| e.file_name().to_string_lossy().starts_with("settings.json.tessel-bak-"))
        .unwrap();
    assert_eq!(serde_json::from_slice::<Value>(&std::fs::read(bak.path()).unwrap()).unwrap(), original);

    let first: Value = serde_json::from_slice(&std::fs::read(&settings).unwrap()).unwrap();
    assert_eq!(first["model"], "opus");
    let cmd = |ev: &str, v: &Value| -> Vec<String> {
        v["hooks"][ev]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|g| g["hooks"].as_array().unwrap().iter())
            .map(|h| h["command"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(
        cmd("Stop", &first),
        vec!["say done".to_string(), "\"C:/Program Files/Tessel/tessel-hook.exe\" status".to_string()]
    );
    for ev in [
        "SessionStart", "UserPromptSubmit", "PreToolUse", "PostToolUse", "PostToolUseFailure", "Notification",
        "SubagentStart", "SubagentStop", "SessionEnd",
    ] {
        assert_eq!(cmd(ev, &first), vec!["\"C:/Program Files/Tessel/tessel-hook.exe\" status".to_string()], "{ev}");
        assert_eq!(first["hooks"][ev][0]["hooks"][0]["timeout"], 5);
        assert_eq!(first["hooks"][ev][0]["matcher"], "*");
    }
    assert_eq!(cmd("PermissionRequest", &first), vec!["\"C:/Program Files/Tessel/tessel-hook.exe\" permission".to_string()]);
    assert_eq!(first["hooks"]["PermissionRequest"][0]["hooks"][0]["timeout"], 25);

    install_hooks::install(&settings, exe).unwrap();
    let second: Value = serde_json::from_slice(&std::fs::read(&settings).unwrap()).unwrap();
    assert_eq!(first, second, "second run changes nothing");
    assert_eq!(backups(), 1, "unchanged settings are not rewritten or re-backed-up");

    // Moving the exe updates the existing entry instead of adding one.
    install_hooks::install(&settings, std::path::Path::new("D:\\t\\tessel-hook.exe")).unwrap();
    let third: Value = serde_json::from_slice(&std::fs::read(&settings).unwrap()).unwrap();
    assert_eq!(cmd("Stop", &third), vec!["say done".to_string(), "\"D:/t/tessel-hook.exe\" status".to_string()]);
}

#[test]
fn install_creates_missing_settings_and_rejects_invalid() {
    let dir = tempfile::tempdir().unwrap();
    let settings = dir.path().join("sub").join("settings.json");
    install_hooks::install(&settings, std::path::Path::new("C:\\t\\tessel-hook.exe")).unwrap();
    let v: Value = serde_json::from_slice(&std::fs::read(&settings).unwrap()).unwrap();
    assert!(v["hooks"]["PermissionRequest"].is_array());

    let bad = dir.path().join("bad.json");
    std::fs::write(&bad, "{ not json").unwrap();
    assert!(install_hooks::install(&bad, std::path::Path::new("C:\\t\\tessel-hook.exe")).is_err());
    assert_eq!(std::fs::read_to_string(&bad).unwrap(), "{ not json", "invalid settings left untouched");
}

/// The CLI and the tray both report the install with this text.
#[test]
fn install_report_text() {
    let dir = tempfile::tempdir().unwrap();
    let settings = dir.path().join("settings.json");
    std::fs::write(&settings, "{}").unwrap();
    let missing = dir.path().join("tessel-hook.exe");
    let first = install_hooks::install_and_describe(&settings, &missing).unwrap();
    assert!(first.contains("not found"), "{first}");
    assert!(first.contains("Installed Tessel hooks in") && first.contains("Backup:"), "{first}");
    std::fs::write(&missing, "").unwrap();
    let again = install_hooks::install_and_describe(&settings, &missing).unwrap();
    assert!(again.starts_with("Tessel hooks already installed"), "{again}");
}

/// Quitting the host releases waiting hooks with no decision even while a device is connected.
#[tokio::test]
async fn host_shutdown_releases_waiting_hooks() {
    let dir = tempfile::tempdir().unwrap();
    let h = tessel_host::server::spawn_test(dir.path()).await;
    let _ws = connect_device(&h, "phone").await;
    let port = h.lo.port();
    let body = perm("s1", "Bash", json!({"command":"ls"})).to_string();
    let req = tokio::spawn(async move { post(port, "/hooks/permission", &body).await });
    for _ in 0..100 {
        if !h.state.agents.pending().is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(h.state.agents.pending().len(), 1);
    h.state.shutdown();
    let (_, resp) = tokio::time::timeout(Duration::from_secs(2), req).await.unwrap().unwrap();
    assert_eq!(serde_json::from_str::<Value>(&resp).unwrap(), json!({"decision":"none"}));
}
