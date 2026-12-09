//! Action execution against `RecordingBackend`. Nothing here touches the real OS.
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;
use tessel_core::config::{Action, MediaCmd, PowerCmd, Step};
use tessel_core::NavCmd;
use tessel_host::actions::{
    parse_hotkey, run_action, run_action_gated, ActionError, ActionRunner, Backend, Call, InputGate, Key, NavSink,
    RecordingBackend,
};
use tessel_host::server::spawn_test;
use tokio_tungstenite::tungstenite::Message;

#[derive(Default)]
struct Nav(Vec<NavCmd>);
impl NavSink for Nav {
    fn nav(&mut self, cmd: NavCmd) -> Result<(), String> {
        self.0.push(cmd);
        Ok(())
    }
}

fn hotkey(s: &str) -> Action {
    Action::Hotkey(s.into())
}

#[tokio::test]
async fn hotkey_presses_then_releases_in_reverse() {
    let b = RecordingBackend::new();
    run_action(&b, &hotkey("ctrl+shift+b"), &mut Nav::default()).await.unwrap();
    assert_eq!(
        b.calls(),
        vec![
            Call::KeyDown(Key::Control),
            Call::KeyDown(Key::Shift),
            Call::KeyDown(Key::Unicode('b')),
            Call::KeyUp(Key::Unicode('b')),
            Call::KeyUp(Key::Shift),
            Call::KeyUp(Key::Control),
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn multi_respects_delay() {
    let b = Arc::new(RecordingBackend::new());
    let a = Action::Multi(vec![
        Step { action: Action::Text("a".into()), delay_ms: 0 },
        Step { action: Action::Text("b".into()), delay_ms: 500 },
    ]);
    let b2 = b.clone();
    let t = tokio::spawn(async move { run_action(&*b2, &a, &mut Nav::default()).await });
    tokio::time::sleep(Duration::from_millis(499)).await;
    assert_eq!(b.calls(), vec![Call::Text("a".into())], "second step must wait for its delay");
    tokio::time::sleep(Duration::from_millis(2)).await;
    t.await.unwrap().unwrap();
    assert_eq!(b.calls(), vec![Call::Text("a".into()), Call::Text("b".into())]);
}

#[tokio::test(start_paused = true)]
async fn guard_releases_on_cancel() {
    let b = Arc::new(RecordingBackend::new());
    let a = Action::Multi(vec![Step { action: hotkey("ctrl+c"), delay_ms: 0 }]);
    let b2 = b.clone();
    let t = tokio::spawn(async move { run_action(&*b2, &a, &mut Nav::default()).await });
    while b.calls().len() < 2 {
        tokio::task::yield_now().await; // wait until both keys are down, task parked in the hold
    }
    assert_eq!(b.calls(), vec![Call::KeyDown(Key::Control), Call::KeyDown(Key::Unicode('c'))]);
    t.abort();
    let _ = t.await;
    assert_eq!(
        b.calls()[2..],
        [Call::KeyUp(Key::Unicode('c')), Call::KeyUp(Key::Control)],
        "aborting mid-action releases every held key"
    );
}

#[tokio::test]
async fn elevated_foreground_gives_banner_error() {
    let b = RecordingBackend::new();
    b.set_elevated(true);
    for a in [hotkey("ctrl+a"), Action::Text("hi".into()), Action::Multi(vec![Step { action: hotkey("a"), delay_ms: 0 }])] {
        let e = run_action(&b, &a, &mut Nav::default()).await.unwrap_err();
        assert_eq!(e.to_string(), "target window is admin; Tessel can't send keys to it");
    }
    assert!(b.calls().is_empty(), "no key may be sent to an elevated window");
    // Actions that don't inject keystrokes still work.
    run_action(&b, &Action::Media(MediaCmd::Mute), &mut Nav::default()).await.unwrap();
    assert_eq!(b.calls(), vec![Call::Media(MediaCmd::Mute)]);
}

#[test]
fn parse_hotkey_rejects_unknown() {
    assert!(parse_hotkey("ctrl+bogus").unwrap_err().to_string().contains("bogus"));
    assert!(parse_hotkey("").is_err());
    assert!(parse_hotkey("ctrl+").is_err());
    assert!(parse_hotkey("ab").is_err());
    assert_eq!(parse_hotkey("Ctrl+ALT+Del").unwrap(), vec![Key::Control, Key::Alt, Key::Delete]);
    assert_eq!(parse_hotkey("win+f12").unwrap(), vec![Key::Meta, Key::F12]);
    assert_eq!(parse_hotkey("ctrl+plus").unwrap(), vec![Key::Control, Key::Unicode('+')]);
    assert!(parse_hotkey("f25").is_err());
}

#[tokio::test]
async fn simple_actions_reach_backend_and_nav_goes_to_sink() {
    let b = RecordingBackend::new();
    let mut nav = Nav::default();
    let a = Action::Multi(vec![
        Step { action: Action::Launch { path: "notepad".into(), args: vec!["x y".into()] }, delay_ms: 0 },
        Step { action: Action::Url("https://example.com".into()), delay_ms: 0 },
        Step { action: Action::Power(PowerCmd::Lock), delay_ms: 0 },
        Step { action: Action::Folder("apps".into()), delay_ms: 0 },
        Step { action: Action::Back, delay_ms: 0 },
    ]);
    run_action(&b, &a, &mut nav).await.unwrap();
    assert_eq!(
        b.calls(),
        vec![
            Call::Launch("notepad".into(), vec!["x y".into()]),
            Call::OpenUrl("https://example.com".into()),
            Call::Power(PowerCmd::Lock),
        ]
    );
    assert_eq!(nav.0, vec![NavCmd::Folder("apps".into()), NavCmd::Back]);
}

#[tokio::test]
async fn failing_step_stops_multi_and_releases_keys() {
    let b = RecordingBackend::new();
    let a = Action::Multi(vec![
        Step { action: hotkey("ctrl+a"), delay_ms: 0 },
        Step { action: hotkey("ctrl+nope"), delay_ms: 0 },
        Step { action: Action::Text("never".into()), delay_ms: 0 },
    ]);
    assert!(run_action(&b, &a, &mut Nav::default()).await.is_err());
    assert!(!b.calls().contains(&Call::Text("never".into())));
    assert_eq!(b.calls().len(), 4); // ctrl, a down; a, ctrl up
}


// ---- gate + panic safety ----

#[tokio::test(start_paused = true)]
async fn delay_does_not_hold_gate() {
    let b = Arc::new(RecordingBackend::new());
    let gate = Arc::new(InputGate::default());
    let a = Action::Multi(vec![
        Step { action: Action::Text("a".into()), delay_ms: 0 },
        Step { action: Action::Text("late".into()), delay_ms: 60_000 },
    ]);
    let (b2, g2) = (b.clone(), gate.clone());
    let slow = tokio::spawn(async move { run_action_gated(&*b2, &a, &mut Nav::default(), Some(&g2)).await });
    tokio::time::sleep(Duration::from_millis(100)).await; // A is now inside its 60 s delay
    let start = tokio::time::Instant::now();
    run_action_gated(&*b, &hotkey("ctrl+c"), &mut Nav::default(), Some(&gate)).await.unwrap();
    assert!(start.elapsed() < Duration::from_millis(100), "B ran immediately, not after A's delay");
    slow.abort();
}

#[tokio::test(start_paused = true)]
async fn stale_press_dropped_with_busy_error() {
    let b = RecordingBackend::new();
    let gate = InputGate::default();
    let _held = gate.acquire().await.unwrap();
    let start = tokio::time::Instant::now();
    let e = run_action_gated(&b, &hotkey("ctrl+c"), &mut Nav::default(), Some(&gate)).await.unwrap_err();
    assert_eq!(e, ActionError::Busy);
    assert_eq!(e.to_string(), "busy: another action is sending keys");
    assert_eq!(start.elapsed(), Duration::from_millis(500));
    assert!(b.calls().is_empty());
}

#[tokio::test]
async fn stale_press_dropped_with_banner() {
    let d = tempfile::tempdir().unwrap();
    let (h, mut ws) = connect(d.path()).await;
    let b = Arc::new(RecordingBackend::new());
    let runner = ActionRunner::new(&h.state, b.clone());
    h.state.set_handler(runner.clone());
    expect(&mut ws, "snapshot").await;
    let _held = runner.gate().acquire().await.unwrap(); // another action is mid-keystroke
    press(&mut ws, "home/0,0").await;
    let banner = expect(&mut ws, "banner").await;
    assert_eq!(banner["level"], "warn");
    assert_eq!(banner["text"], "busy: another action is sending keys");
    drop(_held);
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(b.calls().is_empty(), "dropped press must not run later");
}

/// Wraps RecordingBackend; panics on chosen keys.
struct Panicky {
    inner: RecordingBackend,
    down_panics: Option<Key>,
    up_panics: Option<Key>,
}
impl Backend for Panicky {
    fn key_down(&self, k: Key) {
        if Some(k) == self.down_panics {
            panic!("boom down");
        }
        self.inner.key_down(k)
    }
    fn key_up(&self, k: Key) {
        self.inner.key_up(k);
        if Some(k) == self.up_panics {
            panic!("boom up");
        }
    }
    fn text(&self, s: &str) { self.inner.text(s) }
    fn launch(&self, p: &str, a: &[String]) -> anyhow::Result<()> { self.inner.launch(p, a) }
    fn open_url(&self, u: &str) -> anyhow::Result<()> { self.inner.open_url(u) }
    fn media(&self, c: MediaCmd) -> anyhow::Result<()> { self.inner.media(c) }
    fn power(&self, c: PowerCmd) -> anyhow::Result<()> { self.inner.power(c) }
    fn foreground_elevated(&self) -> bool { false }
}

#[tokio::test(start_paused = true)]
async fn guard_releases_after_panic_in_step() {
    let gate = Arc::new(InputGate::default());
    // A step panics after pressing ctrl: ctrl must still be released, and the gate stays usable.
    let b = Arc::new(Panicky { inner: RecordingBackend::new(), down_panics: Some(Key::Unicode('b')), up_panics: None });
    let (b2, g2) = (b.clone(), gate.clone());
    let r = tokio::spawn(async move {
        run_action_gated(&*b2, &hotkey("ctrl+b"), &mut Nav::default(), Some(&g2)).await
    })
    .await;
    assert!(r.unwrap_err().is_panic());
    assert_eq!(b.inner.calls(), vec![Call::KeyDown(Key::Control), Call::KeyUp(Key::Control)]);
    run_action_gated(&*b, &hotkey("ctrl+a"), &mut Nav::default(), Some(&gate)).await.unwrap();
    assert_eq!(b.inner.calls().len(), 6, "host keeps working after the panic");

    // A release that panics must not stop the remaining releases (and must not abort the host).
    let b = Panicky { inner: RecordingBackend::new(), down_panics: None, up_panics: Some(Key::Unicode('a')) };
    run_action_gated(&b, &hotkey("ctrl+shift+a"), &mut Nav::default(), Some(&gate)).await.unwrap();
    assert_eq!(
        b.inner.calls()[3..],
        [Call::KeyUp(Key::Unicode('a')), Call::KeyUp(Key::Shift), Call::KeyUp(Key::Control)]
    );
}

// ---- end to end through the WS handler ----

type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

const HOME: &str = r#"name = "Home"
grid = { cols = 3, rows = 1 }

[[tile]]
pos = [0, 0]
label = "Copy"
on.tap = { hotkey = "ctrl+c" }

[[tile]]
pos = [1, 0]
label = "Go"
on.tap = { multi = [ { action = { folder = "apps" } }, { action = { text = "x" }, delay_ms = 10 } ] }

[tile.folder]
id = "apps"
grid = { cols = 1, rows = 1 }

[[tile.folder.tile]]
pos = [0, 0]
label = "Back"
on.tap = "back"

[[tile]]
pos = [2, 0]
label = "Slow"
on.tap = { multi = [ { action = { hotkey = "ctrl+v" } }, { action = { text = "late" }, delay_ms = 60000 } ] }
"#;

async fn connect(dir: &std::path::Path) -> (tessel_host::server::TestHost, Ws) {
    std::fs::create_dir_all(dir.join("profiles")).unwrap();
    std::fs::write(dir.join("tessel.toml"), "[devices.default]\nstart_profile = \"home\"\n").unwrap();
    std::fs::write(dir.join("profiles/home.toml"), HOME).unwrap();
    let h = spawn_test(dir).await;
    let (_, token) = h.state.devices.add("phone").unwrap();
    let (ws, _) = tokio_tungstenite::connect_async(format!("ws://{}/ws?token={token}", h.lan)).await.unwrap();
    (h, ws)
}

async fn expect(ws: &mut Ws, t: &str) -> Value {
    loop {
        match tokio::time::timeout(Duration::from_secs(3), ws.next()).await {
            Ok(Some(Ok(Message::Text(m)))) => {
                let v: Value = serde_json::from_str(m.as_str()).unwrap();
                if v["t"] == t {
                    return v;
                }
            }
            Ok(Some(Ok(_))) => {}
            other => panic!("no `{t}`: {other:?}"),
        }
    }
}

async fn press(ws: &mut Ws, tile: &str) {
    ws.send(Message::Text(json!({"t":"press","tile":tile,"kind":"tap"}).to_string().into())).await.unwrap();
}

async fn wait_for(b: &RecordingBackend, n: usize) {
    for _ in 0..300 {
        if b.calls().len() >= n {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("expected {n} calls, got {:?}", b.calls());
}

#[tokio::test]
async fn press_runs_action_and_elevated_sends_banner() {
    let d = tempfile::tempdir().unwrap();
    let (h, mut ws) = connect(d.path()).await;
    let b = Arc::new(RecordingBackend::new());
    ActionRunner::install(&h.state, b.clone());
    expect(&mut ws, "snapshot").await;

    press(&mut ws, "home/0,0").await;
    wait_for(&b, 4).await;
    assert_eq!(b.calls()[0], Call::KeyDown(Key::Control));

    b.set_elevated(true);
    press(&mut ws, "home/0,0").await;
    let banner = expect(&mut ws, "banner").await;
    assert_eq!(banner["level"], "error");
    assert_eq!(banner["text"], "target window is admin; Tessel can't send keys to it");
}

#[tokio::test]
async fn nav_inside_multi_navigates_the_device() {
    let d = tempfile::tempdir().unwrap();
    let (h, mut ws) = connect(d.path()).await;
    let b = Arc::new(RecordingBackend::new());
    ActionRunner::install(&h.state, b.clone());
    expect(&mut ws, "snapshot").await;
    press(&mut ws, "home/1,0").await;
    assert_eq!(expect(&mut ws, "snapshot").await["path"], json!(["apps"]));
    wait_for(&b, 1).await;
    assert_eq!(b.calls(), vec![Call::Text("x".into())]);
}

#[tokio::test]
async fn session_end_aborts_in_flight_actions_and_releases_keys() {
    let d = tempfile::tempdir().unwrap();
    let (h, mut ws) = connect(d.path()).await;
    let b = Arc::new(RecordingBackend::new());
    let runner = ActionRunner::new(&h.state, b.clone());
    h.state.set_handler(runner.clone());
    expect(&mut ws, "snapshot").await;
    let sid = *h.state.sessions.lock().unwrap().keys().next().unwrap();

    press(&mut ws, "home/2,0").await; // hotkey, then a 60 s wait
    wait_for(&b, 4).await;
    assert_eq!(runner.in_flight(sid), 1);
    ws.close(None).await.unwrap();
    for _ in 0..300 {
        if runner.in_flight(sid) == 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(runner.in_flight(sid), 0);
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(b.calls().len(), 4, "the delayed text step must never run");
}

/// Quitting the host aborts in-flight actions (releasing held keys) while devices are connected.
#[tokio::test]
async fn host_shutdown_aborts_in_flight_actions() {
    let d = tempfile::tempdir().unwrap();
    let (h, mut ws) = connect(d.path()).await;
    let b = Arc::new(RecordingBackend::new());
    let runner = ActionRunner::new(&h.state, b.clone());
    h.state.set_handler(runner.clone());
    expect(&mut ws, "snapshot").await;
    let sid = *h.state.sessions.lock().unwrap().keys().next().unwrap();
    press(&mut ws, "home/2,0").await; // hotkey, then a 60 s wait
    wait_for(&b, 4).await;
    assert_eq!(runner.in_flight(sid), 1);
    h.state.shutdown();
    for _ in 0..300 {
        if runner.in_flight(sid) == 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(runner.in_flight(sid), 0);
    let downs = b.calls().iter().filter(|c| matches!(c, Call::KeyDown(_))).count();
    let ups = b.calls().iter().filter(|c| matches!(c, Call::KeyUp(_))).count();
    assert_eq!(downs, ups, "every pressed key released");
}

#[derive(Default)]
struct NoticeNav(Vec<String>);
impl NavSink for NoticeNav {
    fn nav(&mut self, _cmd: NavCmd) -> Result<(), String> {
        Ok(())
    }
    fn notice(&mut self, text: String) {
        self.0.push(text);
    }
}

#[tokio::test]
async fn kill_active_closes_the_foreground_app_and_says_which() {
    let b = RecordingBackend::new();
    let mut nav = NoticeNav::default();
    run_action(&b, &Action::KillActive, &mut nav).await.unwrap();
    assert_eq!(b.calls(), vec![Call::KillForeground]);
    assert_eq!(nav.0, vec!["Closed notepad.exe".to_string()]);
}

#[test]
fn kill_active_reads_from_toml() {
    #[derive(serde::Deserialize)]
    struct T {
        a: Action,
    }
    let t: T = toml::from_str("a = \"kill_active\"").unwrap();
    assert_eq!(t.a, Action::KillActive);
}

fn focus(app: &str, path: Option<&str>) -> Action {
    Action::Focus { app: app.into(), path: path.map(Into::into) }
}

#[tokio::test]
async fn focus_brings_an_open_app_forward_then_the_multi_sends_its_keys() {
    let b = RecordingBackend::new();
    b.set_open("code.exe");
    let a = Action::Multi(vec![
        Step { action: focus("Code.exe", Some("C:/vscode/Code.exe")), delay_ms: 0 },
        Step { action: Action::Hotkey("ctrl+b".into()), delay_ms: 0 },
    ]);
    run_action(&b, &a, &mut Nav::default()).await.unwrap();
    let calls = b.calls();
    assert_eq!(calls[0], Call::Focus("Code.exe".into()));
    assert!(calls.iter().any(|c| matches!(c, Call::KeyDown(_))), "keys go out after focus: {calls:?}");
}

#[tokio::test]
async fn focus_on_a_closed_app_opens_it_and_sends_no_keys() {
    let b = RecordingBackend::new();
    let a = Action::Multi(vec![
        Step { action: focus("Code.exe", Some("C:/vscode/Code.exe")), delay_ms: 0 },
        Step { action: Action::Hotkey("ctrl+b".into()), delay_ms: 0 },
    ]);
    let err = run_action(&b, &a, &mut Nav::default()).await.unwrap_err().to_string();
    assert!(err.contains("VS Code wasn't open"), "{err}");
    assert_eq!(
        b.calls(),
        vec![Call::Focus("Code.exe".into()), Call::Launch("C:/vscode/Code.exe".into(), vec![])]
    );
}

#[tokio::test]
async fn focus_without_a_path_just_says_the_app_is_closed() {
    let b = RecordingBackend::new();
    let err = run_action(&b, &focus("Obsidian.exe", None), &mut Nav::default()).await.unwrap_err().to_string();
    assert_eq!(err, "Obsidian isn't open on the PC.");
    assert_eq!(b.calls(), vec![Call::Focus("Obsidian.exe".into())]);
}

#[test]
fn focus_reads_from_toml() {
    #[derive(serde::Deserialize)]
    struct T {
        a: Action,
    }
    let t: T = toml::from_str("a = { focus = { app = \"Code.exe\", path = \"C:/x/Code.exe\" } }").unwrap();
    assert_eq!(t.a, focus("Code.exe", Some("C:/x/Code.exe")));
    let t: T = toml::from_str("a = { focus = { app = \"Code.exe\" } }").unwrap();
    assert_eq!(t.a, focus("Code.exe", None));
}
