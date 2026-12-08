//! Widget data: palette, timers, gauges, visibility-driven polling, volume and now-playing
//! controls. SMTC and Core Audio are replaced by fakes. Only `real_gauges_shape` reads the real
//! OS (sysinfo/NVML, read-only); `real_os_smoke` is ignored and run by hand.
use futures_util::SinkExt;
use serde_json::{json, Value};
use std::io::Cursor;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tessel_core::config::MediaCmd;
use tessel_host::actions::{ActionRunner, Call, RecordingBackend};
use tessel_host::app::{AppState, Session};
use tessel_host::devices::DeviceId;
use tessel_host::protocol::{Out, PressKind};
use tessel_host::server::spawn_test;
use tessel_host::widgets::gauges::threshold_colour;
use tessel_host::widgets::now_playing::{MediaInfo, MediaSource, NowPlaying};
use tessel_core::config::TimerMode;
use tessel_host::widgets::timer::{Preset, TimerCfg, TimerState, Timers};
use tessel_host::widgets::volume::{VolumeControl, VolumeState};
use tessel_host::widgets::{palette_from_image, BoxFut, WidgetPress, WidgetSource, NOW_PLAYING_FEED};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::sync::Notify;
use tokio_tungstenite::tungstenite::Message;

const HOME: &str = r#"name = "Home"
grid = { cols = 5, rows = 2 }

[[tile]]
pos = [0, 0]
widget = "now_playing"

[[tile]]
pos = [1, 0]
widget = { kind = "timer", minutes = 1 }

[[tile]]
pos = [2, 0]
widget = "volume"

[[tile]]
pos = [3, 0]
widget = { kind = "gauge", metric = "cpu" }

[[tile]]
pos = [1, 1]
widget = "visualizer"

[[tile]]
pos = [0, 1]
label = "Plain"
on.tap = { text = "hi" }

[[tile]]
pos = [2, 1]
widget = "clock"

[[tile]]
pos = [4, 0]
widget = "lyrics"
"#;

fn write_config(dir: &std::path::Path) {
    std::fs::create_dir_all(dir.join("profiles")).unwrap();
    std::fs::write(dir.join("tessel.toml"), "[devices.default]\nstart_profile = \"home\"\n").unwrap();
    std::fs::write(dir.join("profiles/home.toml"), HOME).unwrap();
}

fn state(dir: &std::path::Path) -> Arc<AppState> {
    write_config(dir);
    let cfg = tessel_core::load_dir(dir).unwrap();
    AppState::new(dir.to_path_buf(), cfg, None).unwrap()
}

fn session(st: &AppState) -> (Arc<Session>, UnboundedReceiver<Out>) {
    st.add_session(DeviceId("phone".into()))
}

/// Every JSON message queued for a session so far.
fn drain(rx: &mut UnboundedReceiver<Out>) -> Vec<Value> {
    let mut v = vec![];
    while let Ok(out) = rx.try_recv() {
        if let Out::Text(t) = out {
            v.push(serde_json::from_str(&t).unwrap());
        }
    }
    v
}

fn widgets_for(msgs: &[Value], tile: &str) -> Vec<Value> {
    msgs.iter().filter(|m| m["t"] == "widget" && m["tile"] == tile).map(|m| m["data"].clone()).collect()
}

fn png(colours: &[[u8; 3]]) -> Vec<u8> {
    // Vertical stripes, one per colour.
    let w = 30 * colours.len() as u32;
    let img = image::RgbImage::from_fn(w, 30, |x, _| image::Rgb(colours[(x / 30) as usize]));
    let mut out = Cursor::new(vec![]);
    img.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

// ---------------------------------------------------------------- palette, gauges, timers

#[test]
fn palette_returns_three_hex() {
    let p = palette_from_image(&png(&[[255, 0, 0], [0, 255, 0], [0, 0, 255]]));
    for c in &p {
        assert!(c.len() == 7 && c.starts_with('#'), "{c}");
        assert!(c[1..].chars().all(|ch| ch.is_ascii_hexdigit() && !ch.is_ascii_uppercase()), "{c}");
    }
    let mut sorted = p.to_vec();
    sorted.sort();
    assert_eq!(sorted, ["#0000ff", "#00ff00", "#ff0000"], "three stripes give their three colours");
    // A one-colour image still yields three entries; garbage bytes do not panic.
    assert_eq!(palette_from_image(&png(&[[10, 20, 30]])), ["#0a141e", "#0a141e", "#0a141e"]);
    assert_eq!(palette_from_image(b"not an image").len(), 3);
}

#[test]
fn gauge_threshold_colour() {
    assert_eq!(threshold_colour(0.0), "normal");
    assert_eq!(threshold_colour(69.9), "normal");
    assert_eq!(threshold_colour(70.0), "amber");
    assert_eq!(threshold_colour(89.9), "amber");
    assert_eq!(threshold_colour(90.0), "red");
    assert_eq!(threshold_colour(100.0), "red");
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64
}

#[test]
fn timer_survives_restart() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("timers.toml");
    let mut t = Timers::load(&path);
    t.toggle("home/1,0", 25, now_ms()); // start
    t.toggle("home/2,0", 5, now_ms()); // start ...
    let paused_at = now_ms();
    t.toggle("home/2,0", 5, paused_at + 10_000); // ... and pause after 10 s
    drop(t);

    let t = Timers::load(&path);
    let s = t.state("home/1,0", 25, now_ms());
    assert!(s.running);
    assert_eq!(s.total_s, 1500);
    assert!((1499..=1500).contains(&s.remaining_s), "remaining {}", s.remaining_s);
    let s = t.state("home/2,0", 5, now_ms() + 60_000);
    assert!(!s.running, "paused timer stays paused across restart");
    assert_eq!(s.remaining_s, 290);
    let s = t.state("home/3,0", 2, now_ms());
    assert_eq!((s.remaining_s, s.total_s, s.running), (120, 120, false), "unknown timer is full and idle");
}

#[test]
fn pre_stopwatch_timers_file_loads() {
    // timers.toml as written before the stopwatch: only total/remaining/ends_at.
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("timers.toml");
    std::fs::write(&path, "[\"home/a\"]
total_s = 300
remaining_s = 120

[\"home/b\"]
total_s = 60
remaining_s = 60
ends_at_ms = 1030000
").unwrap();
    let t = Timers::load(&path);
    let a = t.state("home/a", 5, 0);
    assert_eq!((a.remaining_s, a.total_s, a.running, a.mode), (120, 300, false, TimerMode::Countdown));
    let b = t.state("home/b", 1, 1_000_000);
    assert_eq!((b.remaining_s, b.running), (30, true));
    assert!(t.any_running());
}

#[test]
fn timer_finishes_and_resets() {
    let d = tempfile::tempdir().unwrap();
    let mut t = Timers::load(&d.path().join("timers.toml"));
    t.toggle("a", 1, 0);
    assert!(t.tick(59_000).is_empty());
    assert_eq!(t.tick(60_000), vec!["a".to_string()]);
    assert!(t.tick(61_000).is_empty(), "finishes once");
    let s = t.state("a", 1, 61_000);
    assert_eq!((s.remaining_s, s.running), (0, false));
    t.toggle("a", 1, 70_000); // tap on a finished timer starts it again from full
    assert_eq!(t.state("a", 1, 70_000).remaining_s, 60);
    t.reset("a", 1);
    let s = t.state("a", 1, 80_000);
    assert_eq!((s.remaining_s, s.running), (60, false));
    assert!(!t.any_running());
}

fn stopwatch() -> TimerCfg {
    TimerCfg { minutes: 0, mode: TimerMode::Stopwatch }
}

#[test]
fn stopwatch_counts_up() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("timers.toml");
    let mut t = Timers::load(&path);
    let s = t.state("sw", stopwatch(), 0);
    assert_eq!((s.mode, s.elapsed_s, s.running), (TimerMode::Stopwatch, 0, false), "idle at zero");
    t.toggle("sw", stopwatch(), 1_000);
    assert!(t.any_running());
    assert_eq!(t.state("sw", stopwatch(), 62_500).elapsed_s, 61, "whole seconds since start");
    t.toggle("sw", stopwatch(), 11_000); // pause after 10 s
    assert!(!t.any_running());
    let s = t.state("sw", stopwatch(), 500_000);
    assert_eq!((s.elapsed_s, s.running), (10, false), "paused stays put");
    assert!(t.tick(10_000_000).is_empty(), "a stopwatch never finishes");
    t.toggle("sw", stopwatch(), 20_000); // resume: counts on from 10 s
    drop(t);
    let mut t = Timers::load(&path);
    let s = t.state("sw", stopwatch(), 25_000);
    assert_eq!((s.elapsed_s, s.running), (15, true), "survives a restart");
    t.reset("sw", stopwatch());
    let s = t.state("sw", stopwatch(), 30_000);
    assert_eq!((s.elapsed_s, s.running), (0, false));
}

#[test]
fn preset_sets_minutes() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("timers.toml");
    let mut t = Timers::load(&path);
    // Config says 25; the card's "5" chip makes it a 5-minute timer, kept across a restart.
    assert!(t.preset("a", 25, Preset::Minutes(5)));
    assert_eq!(t.state("a", 25, 0), TimerState { remaining_s: 300, total_s: 300, running: false, mode: TimerMode::Countdown, elapsed_s: 0 });
    drop(t);
    let mut t = Timers::load(&path);
    t.toggle("a", 25, 0);
    assert!(!t.preset("a", 25, Preset::Minutes(10)), "no switching while it runs");
    assert_eq!(t.tick(300_000), vec!["a".to_string()], "finishes after the picked 5 minutes");
    // Reset goes back to the picked length, not the config's.
    t.reset("a", 25);
    assert_eq!(t.state("a", 25, 400_000).remaining_s, 300);
    // The stopwatch chip turns it into a stopwatch.
    assert!(t.preset("a", 25, Preset::Stopwatch));
    assert_eq!(t.state("a", 25, 400_000).mode, TimerMode::Stopwatch);
    // Changing the length in config starts over with the config's timer.
    let s = t.state("a", 10, 400_000);
    assert_eq!((s.mode, s.total_s), (TimerMode::Countdown, 600));
    // Presets are the card's chips; anything else is refused.
    assert_eq!(Preset::from_sub("m25"), Some(Preset::Minutes(25)));
    assert_eq!(Preset::from_sub("sw"), Some(Preset::Stopwatch));
    assert_eq!(Preset::from_sub("m7"), None);
}

// ---------------------------------------------------------------- manager: visibility

struct Counting {
    kind: &'static str,
    polls: Arc<AtomicUsize>,
}

impl WidgetSource for Counting {
    fn kind(&self) -> &'static str {
        self.kind
    }
    fn poll(&mut self) -> BoxFut<'_, Option<Value>> {
        let n = self.polls.fetch_add(1, Ordering::SeqCst) + 1;
        Box::pin(async move { Some(json!({ "n": n })) })
    }
}

#[tokio::test(start_paused = true)]
async fn widget_not_polled_when_not_visible() {
    let d = tempfile::tempdir().unwrap();
    let st = state(d.path());
    let polls = Arc::new(AtomicUsize::new(0));
    st.widgets.add_source(Box::new(Counting { kind: "now_playing", polls: polls.clone() }));
    let (a, mut rx_a) = session(&st);
    let (b, mut rx_b) = session(&st);

    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(polls.load(Ordering::SeqCst), 0, "nothing visible, nothing polled");

    // A non-widget tile and a widget of another kind do not start it.
    st.widgets.visible(&b, &["home/0,1".into(), "home/3,0".into()]);
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(polls.load(Ordering::SeqCst), 0);

    st.widgets.visible(&a, &["home/0,0".into()]);
    tokio::time::sleep(Duration::from_millis(2500)).await;
    let n = polls.load(Ordering::SeqCst);
    assert!(n >= 2, "polled about once a second while visible, got {n}");
    let got = widgets_for(&drain(&mut rx_a), "home/0,0");
    assert!(!got.is_empty(), "visible tile gets data");
    assert!(widgets_for(&drain(&mut rx_b), "home/0,0").is_empty(), "only sessions showing the tile get it");

    // Hidden again: polling stops.
    st.widgets.visible(&a, &[]);
    tokio::task::yield_now().await;
    let n = polls.load(Ordering::SeqCst);
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(polls.load(Ordering::SeqCst), n, "stopped once no session shows it");

    // Visible on a session that then disconnects: stops too.
    st.widgets.visible(&b, &["home/0,0".into()]);
    tokio::time::sleep(Duration::from_millis(1500)).await;
    st.widgets.session_ended(&b);
    tokio::task::yield_now().await;
    let n = polls.load(Ordering::SeqCst);
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(polls.load(Ordering::SeqCst), n, "stopped when the session ended");
}

/// Same value every poll: sent once, and again to a session that newly shows the tile.
struct Constant;
impl WidgetSource for Constant {
    fn kind(&self) -> &'static str {
        "gauge"
    }
    fn poll(&mut self) -> BoxFut<'_, Option<Value>> {
        Box::pin(async { Some(json!({ "cpu": 5 })) })
    }
}

#[tokio::test(start_paused = true)]
async fn unchanged_values_not_resent_but_new_viewer_gets_current() {
    let d = tempfile::tempdir().unwrap();
    let st = state(d.path());
    st.widgets.add_source(Box::new(Constant));
    let (a, mut rx_a) = session(&st);
    let (b, mut rx_b) = session(&st);
    st.widgets.visible(&a, &["home/3,0".into()]);
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert_eq!(widgets_for(&drain(&mut rx_a), "home/3,0"), vec![json!({ "cpu": 5 })]);
    st.widgets.visible(&b, &["home/3,0".into()]);
    assert_eq!(widgets_for(&drain(&mut rx_b), "home/3,0"), vec![json!({ "cpu": 5 })], "sent at once");
}

// ---------------------------------------------------------------- now playing

struct FakeMedia {
    info: Mutex<Option<MediaInfo>>,
    changed: Arc<Notify>,
}

impl MediaSource for FakeMedia {
    fn current(&self) -> BoxFut<'_, anyhow::Result<Option<MediaInfo>>> {
        let v = self.info.lock().unwrap().clone();
        Box::pin(async move { Ok(v) })
    }
    fn changed(&self) -> Arc<Notify> {
        self.changed.clone()
    }
}

fn track(pos_ms: u64, art: Option<Vec<u8>>) -> MediaInfo {
    MediaInfo {
        title: "Song".into(),
        artist: "Band".into(),
        album: "Record".into(),
        playing: true,
        pos_ms,
        dur_ms: 200_000,
        art: art.map(Arc::new),
    }
}

#[tokio::test]
async fn now_playing_shape_and_empty() {
    let media = Arc::new(FakeMedia { info: Mutex::new(None), changed: Arc::default() });
    let mut np = NowPlaying::new(media.clone());
    let v = np.poll().await.unwrap();
    assert_eq!(v["playing"], false);
    assert!(v["title"].is_null() && v["art"].is_null() && v["palette"].is_null());

    let art = png(&[[200, 10, 10], [10, 200, 10], [10, 10, 200]]);
    *media.info.lock().unwrap() = Some(track(1000, Some(art)));
    let v = np.poll().await.unwrap();
    assert_eq!((v["title"].as_str(), v["artist"].as_str(), v["album"].as_str()), (Some("Song"), Some("Band"), Some("Record")));
    assert_eq!((v["playing"].as_bool(), v["pos_ms"].as_u64(), v["dur_ms"].as_u64()), (Some(true), Some(1000), Some(200_000)));
    assert!(v["art"].as_str().unwrap().starts_with("data:image/jpeg;base64,"));
    assert!(!v["art_hash"].as_str().unwrap().is_empty());
    assert_eq!(v["palette"].as_array().unwrap().len(), 3);
}

#[tokio::test]
async fn now_playing_art_capped_at_512() {
    use base64::Engine;
    let big = image::RgbImage::from_pixel(1200, 900, image::Rgb([30, 60, 90]));
    let mut bytes = Cursor::new(vec![]);
    big.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
    let media = Arc::new(FakeMedia { info: Mutex::new(Some(track(0, Some(bytes.into_inner())))), changed: Arc::default() });
    let v = NowPlaying::new(media).poll().await.unwrap();
    let b64 = v["art"].as_str().unwrap().trim_start_matches("data:image/jpeg;base64,");
    let jpeg = base64::engine::general_purpose::STANDARD.decode(b64).unwrap();
    let img = image::load_from_memory(&jpeg).unwrap();
    assert_eq!((img.width(), img.height()), (512, 384));
}

#[tokio::test(start_paused = true)]
async fn now_playing_art_sent_once_per_session() {
    let d = tempfile::tempdir().unwrap();
    let st = state(d.path());
    let media = Arc::new(FakeMedia {
        info: Mutex::new(Some(track(0, Some(png(&[[1, 2, 3]]))))),
        changed: Arc::default(),
    });
    st.widgets.add_source(Box::new(NowPlaying::new(media.clone())));
    let (a, mut rx) = session(&st);
    st.widgets.visible(&a, &["home/0,0".into()]);
    tokio::time::sleep(Duration::from_millis(100)).await;
    *media.info.lock().unwrap() = Some(track(1000, Some(png(&[[1, 2, 3]]))));
    media.changed.notify_one(); // an SMTC event: pushed without waiting for the next tick
    tokio::time::sleep(Duration::from_millis(100)).await;
    let got = widgets_for(&drain(&mut rx), "home/0,0");
    assert_eq!(got.len(), 2, "{got:?}");
    assert!(got[0]["art"].is_string());
    assert!(got[1].get("art").is_none(), "art omitted while its hash is unchanged");
    assert_eq!(got[0]["art_hash"], got[1]["art_hash"]);
    assert_eq!(got[1]["pos_ms"], 1000);
}

/// The album-art wallpaper/accent needs now-playing data with no now-playing card on screen: the
/// client lists the reserved feed id in `Visible` and gets the data under that id.
#[tokio::test(start_paused = true)]
async fn now_playing_feed_without_a_tile() {
    let d = tempfile::tempdir().unwrap();
    let st = state(d.path());
    let media = Arc::new(FakeMedia {
        info: Mutex::new(Some(track(0, Some(png(&[[200, 40, 40]]))))),
        changed: Arc::default(),
    });
    st.widgets.add_source(Box::new(NowPlaying::new(media.clone())));
    let (a, mut rx_a) = session(&st);
    let (b, mut rx_b) = session(&st);
    // `b` shows only a gauge: it must not get the feed.
    st.widgets.visible(&b, &["home/3,0".into()]);
    st.widgets.visible(&a, &[NOW_PLAYING_FEED.into()]);
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let got = widgets_for(&drain(&mut rx_a), NOW_PLAYING_FEED);
    assert!(!got.is_empty(), "feed subscriber gets now-playing data");
    assert_eq!(got[0]["title"], "Song");
    assert!(got[0]["art"].is_string(), "art comes with the first frame");
    assert!(got[0]["palette"].is_array());
    assert!(widgets_for(&drain(&mut rx_b), NOW_PLAYING_FEED).is_empty());

    // Alongside a real now-playing tile, both ids get the data (each tracks its own art).
    st.widgets.visible(&a, &["home/0,0".into(), NOW_PLAYING_FEED.into()]);
    *media.info.lock().unwrap() = Some(track(5000, Some(png(&[[200, 40, 40]]))));
    media.changed.notify_one();
    tokio::time::sleep(Duration::from_millis(100)).await;
    let msgs = drain(&mut rx_a);
    assert!(!widgets_for(&msgs, "home/0,0").is_empty());
    assert!(!widgets_for(&msgs, NOW_PLAYING_FEED).is_empty());

    // Dropped from `Visible`: the source stops once nobody wants it.
    st.widgets.visible(&a, &[]);
    tokio::time::sleep(Duration::from_secs(3)).await;
    drain(&mut rx_a);
    *media.info.lock().unwrap() = Some(track(9000, None));
    media.changed.notify_one();
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert!(widgets_for(&drain(&mut rx_a), NOW_PLAYING_FEED).is_empty());

    // The feed id is not a tile: pressing it does nothing.
    assert_eq!(st.widgets.press(&a, NOW_PLAYING_FEED, Some("play"), PressKind::Tap), WidgetPress::Ignored);
}

async fn ws_host(dir: &std::path::Path) -> (tessel_host::server::TestHost, Ws) {
    write_config(dir);
    let h = spawn_test(dir).await;
    let (_, token) = h.state.devices.add("phone").unwrap();
    let (ws, _) = tokio_tungstenite::connect_async(format!("ws://{}/ws?token={token}", h.lan)).await.unwrap();
    (h, ws)
}

type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn press(ws: &mut Ws, tile: &str, kind: &str) {
    ws.send(Message::Text(json!({"t":"press","tile":tile,"kind":kind}).to_string().into())).await.unwrap();
}

async fn wait_calls(b: &RecordingBackend, n: usize) -> Vec<Call> {
    for _ in 0..300 {
        if b.calls().len() >= n {
            return b.calls();
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("expected {n} calls, got {:?}", b.calls());
}

#[tokio::test]
async fn now_playing_subtarget_sends_media() {
    let d = tempfile::tempdir().unwrap();
    let (h, mut ws) = ws_host(d.path()).await;
    let b = Arc::new(RecordingBackend::new());
    ActionRunner::install(&h.state, b.clone());
    press(&mut ws, "home/0,0#prev", "tap").await;
    assert_eq!(wait_calls(&b, 1).await, [Call::Media(MediaCmd::Prev)]);
    press(&mut ws, "home/0,0#play", "tap").await;
    assert_eq!(wait_calls(&b, 2).await[1], Call::Media(MediaCmd::PlayPause));
    press(&mut ws, "home/0,0#next", "tap").await;
    assert_eq!(wait_calls(&b, 3).await[2], Call::Media(MediaCmd::Next));
    // Unknown sub-targets and sub-targets on non-widget tiles do nothing; plain tiles still work.
    press(&mut ws, "home/0,0#bogus", "tap").await;
    press(&mut ws, "home/0,1#next", "tap").await;
    press(&mut ws, "home/0,1", "tap").await;
    assert_eq!(wait_calls(&b, 4).await[3], Call::Text("hi".into()));
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(b.calls().len(), 4);
}

#[tokio::test]
async fn clock_face_preset_over_the_wire() {
    use futures_util::StreamExt;
    let d = tempfile::tempdir().unwrap();
    let (_h, mut ws) = ws_host(d.path()).await;
    ws.send(Message::Text(json!({"t":"visible","widgets":["home/2,1#timer"]}).to_string().into())).await.unwrap();
    // `#timer#m1` is the face's "1 min" chip: the face becomes a one-minute timer.
    press(&mut ws, "home/2,1#timer#m1", "tap").await;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let msg = tokio::time::timeout_at(deadline, ws.next()).await.expect("face update").unwrap().unwrap();
        let Message::Text(t) = msg else { continue };
        let v: Value = serde_json::from_str(t.as_str()).unwrap();
        if v["t"] == "widget" && v["tile"] == "home/2,1#timer" && v["data"]["total_s"] == 60 {
            break;
        }
    }
}

// ---------------------------------------------------------------- volume

#[derive(Default)]
struct FakeVolume {
    state: Mutex<(f32, bool)>,
    sets: Mutex<Vec<f32>>,
}

impl VolumeControl for FakeVolume {
    fn get(&self) -> BoxFut<'_, anyhow::Result<VolumeState>> {
        let (level, muted) = *self.state.lock().unwrap();
        Box::pin(async move { Ok(VolumeState { level, muted }) })
    }
    fn set_level(&self, level: f32) -> BoxFut<'_, anyhow::Result<()>> {
        self.sets.lock().unwrap().push(level);
        self.state.lock().unwrap().0 = level;
        Box::pin(async { Ok(()) })
    }
    fn toggle_mute(&self) -> BoxFut<'_, anyhow::Result<()>> {
        let mut s = self.state.lock().unwrap();
        s.1 = !s.1;
        Box::pin(async { Ok(()) })
    }
}

#[tokio::test(start_paused = true)]
async fn volume_slider_clamps_and_mute_toggles() {
    let d = tempfile::tempdir().unwrap();
    let st = state(d.path());
    let vol = Arc::new(FakeVolume::default());
    st.widgets.install_volume(vol.clone());
    let (a, mut rx) = session(&st);

    st.widgets.slider(&a, "home/2,0", 0.5);
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(vol.sets.lock().unwrap().is_empty(), "slider on a tile the session doesn't show is ignored");

    st.widgets.visible(&a, &["home/2,0".into()]);
    st.widgets.slider(&a, "home/2,0", 1.7);
    st.widgets.slider(&a, "home/2,0", -0.3);
    st.widgets.slider(&a, "home/2,0", f32::NAN);
    st.widgets.slider(&a, "home/0,0", 0.4); // not a volume tile
    tokio::time::sleep(Duration::from_millis(50)).await;
    let sets = vol.sets.lock().unwrap().clone();
    assert_eq!(sets.last(), Some(&0.0), "last drag position wins: {sets:?}");
    assert!(sets.iter().all(|l| *l == 1.0 || *l == 0.0), "clamped, NaN ignored: {sets:?}");
    st.widgets.slider(&a, "home/2,0", 0.25);
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(vol.sets.lock().unwrap().last(), Some(&0.25));

    assert_eq!(st.widgets.press(&a, "home/2,0", Some("mute"), PressKind::Tap), WidgetPress::Handled);
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(vol.state.lock().unwrap().1, "muted");
    let got = widgets_for(&drain(&mut rx), "home/2,0");
    assert_eq!(got.last().unwrap(), &json!({ "level": 0.25, "muted": true }), "{got:?}");
}

// ---------------------------------------------------------------- timer via manager

#[tokio::test(start_paused = true)]
async fn timer_tap_runs_and_finish_alerts_everyone() {
    let d = tempfile::tempdir().unwrap();
    let st = state(d.path());
    let clock = Arc::new(AtomicU64::new(1_000_000));
    let c = clock.clone();
    st.widgets.set_clock(Arc::new(move || c.load(Ordering::SeqCst)));
    let (a, mut rx_a) = session(&st);
    let (_b, mut rx_b) = session(&st);
    st.widgets.visible(&a, &["home/1,0".into()]);
    assert_eq!(widgets_for(&drain(&mut rx_a), "home/1,0"), vec![json!({"remaining_s":60,"total_s":60,"running":false,"mode":"countdown","elapsed_s":0})]);

    assert_eq!(st.widgets.press(&a, "home/1,0", None, PressKind::Tap), WidgetPress::Handled);
    assert_eq!(widgets_for(&drain(&mut rx_a), "home/1,0"), vec![json!({"remaining_s":60,"total_s":60,"running":true,"mode":"countdown","elapsed_s":0})]);

    // Hidden: it keeps running and still finishes.
    st.widgets.visible(&a, &[]);
    clock.fetch_add(60_000, Ordering::SeqCst);
    tokio::time::sleep(Duration::from_millis(1100)).await;
    for rx in [&mut rx_a, &mut rx_b] {
        let msgs = drain(rx);
        assert!(msgs.iter().any(|m| m["t"] == "haptic" && m["pattern"] == "finish"), "{msgs:?}");
        assert!(msgs.iter().any(|m| m["t"] == "banner" && m["level"] == "info" && m["text"] == "Timer done"), "{msgs:?}");
    }

    // Long press resets; state is on disk.
    st.widgets.visible(&a, &["home/1,0".into()]);
    st.widgets.press(&a, "home/1,0", None, PressKind::Long);
    let last = widgets_for(&drain(&mut rx_a), "home/1,0").pop().unwrap();
    assert_eq!(last, json!({"remaining_s":60,"total_s":60,"running":false,"mode":"countdown","elapsed_s":0}));
    assert!(d.path().join("timers.toml").exists());
}

#[tokio::test(start_paused = true)]
async fn clock_card_timer_face() {
    let d = tempfile::tempdir().unwrap();
    let st = state(d.path());
    let clock = Arc::new(AtomicU64::new(1_000_000));
    let c = clock.clone();
    st.widgets.set_clock(Arc::new(move || c.load(Ordering::SeqCst)));
    let (a, mut rx) = session(&st);
    let face = "home/2,1#timer";
    st.widgets.visible(&a, &[face.into()]);
    let first = widgets_for(&drain(&mut rx), face);
    assert_eq!(first, vec![json!({"remaining_s":300,"total_s":300,"running":false,"mode":"countdown","elapsed_s":0})], "a clock's timer face starts as 5 minutes");

    // A preset chip, then tap to start: the face's own timer runs.
    assert_eq!(st.widgets.press(&a, face, Some("m1"), PressKind::Tap), WidgetPress::Handled);
    assert_eq!(st.widgets.press(&a, face, None, PressKind::Tap), WidgetPress::Handled);
    let got = widgets_for(&drain(&mut rx), face);
    assert_eq!(got.last().unwrap(), &json!({"remaining_s":60,"total_s":60,"running":true,"mode":"countdown","elapsed_s":0}), "{got:?}");

    // Stopwatch chip on a stopped face; the stopwatch ticks up while shown.
    st.widgets.press(&a, face, None, PressKind::Long);
    assert_eq!(st.widgets.press(&a, face, Some("sw"), PressKind::Tap), WidgetPress::Handled);
    st.widgets.press(&a, face, None, PressKind::Tap);
    clock.fetch_add(3_000, Ordering::SeqCst);
    tokio::time::sleep(Duration::from_millis(1100)).await;
    let got = widgets_for(&drain(&mut rx), face);
    assert_eq!(got.last().unwrap()["elapsed_s"], 3, "{got:?}");
    assert_eq!(got.last().unwrap()["mode"], "stopwatch");

    // Not a clock: no face. A preset on a non-timer widget is ignored.
    assert_eq!(st.widgets.press(&a, "home/0,0#timer", None, PressKind::Tap), WidgetPress::Ignored);
    assert_eq!(st.widgets.press(&a, "home/2,0", Some("m5"), PressKind::Tap), WidgetPress::Ignored);
    // The clock tile itself stays a plain tile.
    assert_eq!(st.widgets.press(&a, "home/2,1", None, PressKind::Tap), WidgetPress::NotWidget);
}

#[tokio::test(start_paused = true)]
async fn timer_tick_runs_only_while_a_timer_runs() {
    let d = tempfile::tempdir().unwrap();
    let st = state(d.path());
    let clock = Arc::new(AtomicU64::new(1_000_000));
    let c = clock.clone();
    st.widgets.set_clock(Arc::new(move || c.load(Ordering::SeqCst)));
    let (a, mut rx) = session(&st);
    let (tile, face) = ("home/1,0", "home/2,1#timer");

    // Shown but idle: sent once, no 1 Hz task.
    st.widgets.visible(&a, &[tile.into(), face.into()]);
    assert!(!st.widgets.timers_ticking(), "an idle timer on screen must not tick");

    // Running: ticks. Paused: stops.
    st.widgets.press(&a, tile, None, PressKind::Tap);
    assert!(st.widgets.timers_ticking());
    st.widgets.press(&a, tile, None, PressKind::Tap);
    assert!(!st.widgets.timers_ticking(), "paused: no tick");

    // A stopwatch with no card on screen keeps time, then reset stops the tick.
    st.widgets.press(&a, face, Some("sw"), PressKind::Tap);
    st.widgets.press(&a, face, None, PressKind::Tap);
    st.widgets.visible(&a, &[]);
    assert!(st.widgets.timers_ticking(), "a running stopwatch keeps time while hidden");
    st.widgets.visible(&a, &[face.into()]);
    st.widgets.press(&a, face, None, PressKind::Long);
    assert!(!st.widgets.timers_ticking(), "reset: no tick");

    // A countdown that finishes stops the tick by itself.
    st.widgets.press(&a, tile, None, PressKind::Long);
    st.widgets.press(&a, tile, None, PressKind::Tap);
    assert!(st.widgets.timers_ticking());
    clock.fetch_add(61_000, Ordering::SeqCst);
    tokio::time::sleep(Duration::from_millis(1100)).await;
    tokio::task::yield_now().await;
    assert!(!st.widgets.timers_ticking(), "finished: no tick");
    assert!(drain(&mut rx).iter().any(|m| m["t"] == "haptic" && m["pattern"] == "finish"));
}

#[tokio::test(start_paused = true)]
async fn orphaned_timers_are_pruned_on_reload() {
    let d = tempfile::tempdir().unwrap();
    let st = state(d.path());
    let clock = Arc::new(AtomicU64::new(1_000_000));
    let c = clock.clone();
    st.widgets.set_clock(Arc::new(move || c.load(Ordering::SeqCst)));
    let (a, _rx) = session(&st);
    // A running stopwatch on the clock face, a running countdown on the timer tile.
    let face = "home/2,1#timer";
    st.widgets.visible(&a, &[face.into(), "home/1,0".into()]);
    st.widgets.press(&a, face, Some("sw"), PressKind::Tap);
    st.widgets.press(&a, face, None, PressKind::Tap);
    st.widgets.press(&a, "home/1,0", None, PressKind::Tap);
    assert!(st.widgets.timers_ticking());

    // The clock moves (it has no id, so its key changes) and the timer tile is deleted.
    let moved = HOME.replace("pos = [2, 1]
widget = \"clock\"", "pos = [3, 1]
widget = \"clock\"")
        .replace("[[tile]]
pos = [1, 0]
widget = { kind = \"timer\", minutes = 1 }

", "");
    assert_ne!(moved, HOME);
    std::fs::write(d.path().join("profiles/home.toml"), &moved).unwrap();
    tessel_host::reload::reload_now(&st);
    assert!(!st.widgets.timers_ticking(), "orphans can't keep the tick alive");
    let left = Timers::load(&d.path().join("timers.toml"));
    assert_eq!(left.keys().count(), 0, "orphans are gone from timers.toml too");

    // A tile with an id keeps its timer when it moves.
    let keyed = moved.replace("pos = [3, 1]
widget = \"clock\"", "id = \"clk\"
pos = [3, 1]
widget = \"clock\"");
    std::fs::write(d.path().join("profiles/home.toml"), &keyed).unwrap();
    tessel_host::reload::reload_now(&st);
    st.widgets.visible(&a, &["home/clk#timer".into()]);
    st.widgets.press(&a, "home/clk#timer", None, PressKind::Tap);
    let at_new_pos = keyed.replace("pos = [3, 1]
widget = \"clock\"", "pos = [2, 1]
widget = \"clock\"");
    std::fs::write(d.path().join("profiles/home.toml"), &at_new_pos).unwrap();
    tessel_host::reload::reload_now(&st);
    assert!(st.widgets.timers_ticking(), "a keyed card keeps its running timer when moved");
    let left = Timers::load(&d.path().join("timers.toml"));
    assert_eq!(left.keys().collect::<Vec<_>>(), vec!["home/clk#timer"]);
}

// ---------------------------------------------------------------- real OS (read-only)

#[tokio::test]
async fn real_gauges_shape() {
    let mut g = tessel_host::widgets::gauges::Gauges::new().unwrap();
    g.poll().await;
    let v = g.poll().await.unwrap();
    for k in ["cpu", "ram", "net_up", "net_down"] {
        assert!(v[k].is_number(), "{k} in {v}");
    }
    assert_eq!(v["history"]["cpu"].as_array().unwrap().len(), 2);
    assert!(v["levels"]["cpu"].is_string());
    for k in ["cpu", "ram", "gpu"] {
        assert!(v["top"][k].is_array(), "top.{k} in {}", v["top"]);
    }
    let ram = v["top"]["ram"].as_array().unwrap();
    assert_eq!(ram.len(), 3, "some process always uses memory");
    assert!(ram[0]["name"].is_string() && ram[0]["pid"].is_u64() && ram[0]["value"].as_f64().unwrap() > 0.0);
    if v["gpu"].is_number() {
        assert!(v["gpu_info"]["vram_total_mb"].as_u64().unwrap() > 0, "{}", v["gpu_info"]);
    }
}

/// Reads the real media session and master volume (no changes). Run by hand:
/// `cargo test --test widgets real_os_smoke -- --ignored --nocapture`
#[cfg(windows)]
#[tokio::test]
#[ignore]
async fn real_os_smoke() {
    let smtc: Arc<dyn MediaSource> = Arc::new(tessel_host::widgets::now_playing::Smtc::new().unwrap());
    let mut v = NowPlaying::new(smtc).poll().await.unwrap();
    if let Some(a) = v.get_mut("art").filter(|a| a.is_string()) {
        *a = json!(format!("<{} chars>", a.as_str().unwrap().len()));
    }
    println!("now playing: {v}");
    let vol = tessel_host::widgets::volume::CoreAudio::new().unwrap();
    println!("volume: {:?}", vol.get().await.unwrap());
    let mut g = tessel_host::widgets::gauges::Gauges::new().unwrap();
    g.poll().await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    println!("gauges: {}", g.poll().await.unwrap());
}

// ---------------------------------------------------------------- hung OS calls

/// A media source on a real `ComWorker` whose first call never returns, like a hung app's SMTC.
struct HangingMedia {
    worker: tessel_host::widgets::ComWorker<()>,
    hang_next: std::sync::atomic::AtomicBool,
}

impl MediaSource for HangingMedia {
    fn current(&self) -> BoxFut<'_, anyhow::Result<Option<MediaInfo>>> {
        let hang = self.hang_next.swap(false, Ordering::SeqCst);
        Box::pin(async move {
            self.worker
                .run(move |_| {
                    if hang {
                        loop {
                            std::thread::park(); // stuck for good; the thread is abandoned
                        }
                    }
                    Some(track(5, None))
                })
                .await
        })
    }
    fn changed(&self) -> Arc<Notify> {
        Arc::default()
    }
}

#[tokio::test]
async fn hung_com_call_times_out_and_recovers() {
    let worker = tessel_host::widgets::ComWorker::spawn("test-hang", Duration::from_millis(200), || ()).unwrap();
    let media = Arc::new(HangingMedia { worker, hang_next: true.into() });
    let mut np = NowPlaying::new(media.clone());
    let t0 = std::time::Instant::now();
    let v = np.poll().await.unwrap();
    assert_eq!(v["playing"], false, "hung call reads as nothing playing: {v}");
    assert!(v["title"].is_null());
    assert!(t0.elapsed() < Duration::from_secs(2), "gave up after the timeout");
    let v = np.poll().await.unwrap();
    assert_eq!(v["title"], "Song", "next call goes to a fresh worker thread: {v}");
    assert_eq!(np.poll().await.unwrap()["pos_ms"], 5);
    assert!(t0.elapsed() < Duration::from_secs(2));
}

// ---- visualizer ----

use tessel_host::widgets::visualizer::{Capture, CaptureGuard, Ring, BANDS, FFT_SIZE};

const VIZ: &str = "home/1,1";

/// Fake loopback: counts starts and live guards; optionally plays a 1 kHz tone or fails.
struct FakeCapture {
    starts: AtomicUsize,
    live: Arc<AtomicUsize>,
    tone: bool,
    fail: bool,
    rings: Mutex<Vec<Ring>>,
    device: Mutex<String>,
}

impl FakeCapture {
    fn new(tone: bool, fail: bool) -> Arc<Self> {
        Arc::new(Self { starts: 0.into(), live: Arc::default(), tone, fail, rings: Mutex::default(), device: Mutex::new("speakers".into()) })
    }
}

struct Live(Arc<AtomicUsize>);
impl Drop for Live {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Capture for FakeCapture {
    fn device_id(&self) -> Option<String> {
        Some(self.device.lock().unwrap().clone())
    }

    fn start(&self, ring: Ring) -> anyhow::Result<CaptureGuard> {
        self.starts.fetch_add(1, Ordering::SeqCst);
        anyhow::ensure!(!self.fail, "no output device");
        self.rings.lock().unwrap().push(ring.clone());
        self.live.fetch_add(1, Ordering::SeqCst);
        if self.tone {
            let tone = (0..FFT_SIZE).map(|i| (std::f32::consts::TAU * 1000.0 * i as f32 / 48_000.0).sin());
            ring.push(tone, 1, 48_000);
            // Keep "delivering" so the host sees a live stream.
            let (r, live) = (ring.clone(), self.live.clone());
            std::thread::spawn(move || {
                while live.load(Ordering::SeqCst) > 0 {
                    r.push(std::iter::repeat_n(0.0, 1), 1, 48_000);
                    std::thread::sleep(Duration::from_millis(5));
                }
            });
        }
        Ok(Box::new(Live(self.live.clone())))
    }
}

async fn until(what: &str, mut cond: impl FnMut() -> bool) {
    for _ in 0..600 {
        if cond() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("timed out waiting for {what}");
}

#[tokio::test]
async fn visualizer_capture_stops_when_hidden() {
    let d = tempfile::tempdir().unwrap();
    let st = state(d.path());
    let cap = FakeCapture::new(false, false);
    st.widgets.set_visualizer_capture(cap.clone());
    let (a, _rx) = session(&st);

    tokio::time::sleep(Duration::from_millis(100)).await;
    st.widgets.visible(&a, &["home/0,1".into(), "home/3,0".into()]);
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(cap.starts.load(Ordering::SeqCst), 0, "no visualizer on screen, no capture");

    st.widgets.visible(&a, &[VIZ.into()]);
    until("capture start", || cap.live.load(Ordering::SeqCst) == 1).await;
    st.widgets.visible(&a, &[VIZ.into(), "home/3,0".into()]);
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(cap.starts.load(Ordering::SeqCst), 1, "still one capture");

    st.widgets.visible(&a, &[]);
    until("capture stop", || cap.live.load(Ordering::SeqCst) == 0).await;

    st.widgets.visible(&a, &[VIZ.into()]);
    until("restart", || cap.live.load(Ordering::SeqCst) == 1).await;
    st.widgets.session_ended(&a);
    until("stop on disconnect", || cap.live.load(Ordering::SeqCst) == 0).await;
}

#[tokio::test]
async fn visualizer_frames_go_only_to_viewers() {
    let d = tempfile::tempdir().unwrap();
    let st = state(d.path());
    st.widgets.set_visualizer_capture(FakeCapture::new(true, false));
    let (a, _rx_a) = session(&st);
    let (b, _rx_b) = session(&st);
    st.widgets.visible(&a, &[VIZ.into()]);
    st.widgets.visible(&b, &["home/3,0".into()]);
    let mut frame = None;
    until("a frame", || {
        frame = a.take_frame();
        frame.is_some()
    })
    .await;
    let f = frame.unwrap();
    assert_eq!((f.len(), f[0]), (1 + BANDS, 0x56));
    let peak = f[1..].iter().enumerate().max_by_key(|(_, v)| **v).unwrap().0;
    assert!((20..=26).contains(&peak), "1 kHz tone is mid-spectrum (smoothing may still be rising), got band {peak}");
    assert!(b.take_frame().is_none(), "sessions without a visualizer get no frames");
}

#[tokio::test]
async fn slow_session_keeps_at_most_one_pending_frame() {
    let d = tempfile::tempdir().unwrap();
    let st = state(d.path());
    let (a, mut rx) = session(&st);
    for i in 0..100u8 {
        a.send_frame(vec![0x56, i]);
    }
    assert_eq!(a.take_frame(), Some(vec![0x56, 99]), "only the newest frame is kept");
    assert_eq!(a.take_frame(), None);

    // Through the host: a session that never drains still holds a single frame.
    st.widgets.set_visualizer_capture(FakeCapture::new(true, false));
    st.widgets.visible(&a, &[VIZ.into()]);
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert!(a.take_frame().is_some());
    assert!(a.take_frame().is_none());
    assert!(rx.try_recv().is_err(), "frames never use the unbounded text channel");
}

#[tokio::test]
async fn visualizer_silence_drops_to_one_fps() {
    let d = tempfile::tempdir().unwrap();
    let st = state(d.path());
    st.widgets.set_visualizer_capture(FakeCapture::new(false, false));
    let (a, _rx) = session(&st);
    st.widgets.visible(&a, &[VIZ.into()]);
    let mut n = 0;
    let t = std::time::Instant::now();
    while t.elapsed() < Duration::from_millis(2500) {
        if a.take_frame().is_some() {
            n += 1;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert!((2..=4).contains(&n), "silent PC: about one frame a second, got {n} in 2.5 s");
}

#[tokio::test]
async fn visualizer_capture_failure_sends_nothing_and_retries_on_toggle() {
    let d = tempfile::tempdir().unwrap();
    let st = state(d.path());
    let cap = FakeCapture::new(false, true);
    st.widgets.set_visualizer_capture(cap.clone());
    let (a, _rx) = session(&st);
    st.widgets.visible(&a, &[VIZ.into()]);
    until("first attempt", || cap.starts.load(Ordering::SeqCst) == 1).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(cap.starts.load(Ordering::SeqCst), 1, "no retry loop");
    assert!(a.take_frame().is_none());
    st.widgets.visible(&a, &[VIZ.into(), "home/3,0".into()]);
    until("retry", || cap.starts.load(Ordering::SeqCst) == 2).await;
}

/// By hand with music playing: `cargo test -p tessel-host real_loopback -- --ignored --nocapture`.
#[test]
#[ignore]
fn real_loopback() {
    let ring = Ring::default();
    let _g = tessel_host::widgets::visualizer::CpalCapture.start(ring.clone()).expect("loopback starts");
    std::thread::sleep(Duration::from_secs(1));
    let (s, rate, pushed) = ring.snapshot();
    let b = tessel_host::widgets::visualizer::bands(&s, rate, BANDS);
    println!("rate {rate}, pushed {pushed}, peak {:.2}", b.iter().cloned().fold(0.0, f32::max));
    assert!(rate > 0 || pushed == 0);
}

#[tokio::test]
async fn stream_error_triggers_reopen() {
    let d = tempfile::tempdir().unwrap();
    let st = state(d.path());
    let cap = FakeCapture::new(true, false);
    st.widgets.set_visualizer_capture(cap.clone());
    let (a, _rx) = session(&st);
    st.widgets.visible(&a, &[VIZ.into()]);
    until("first capture", || cap.starts.load(Ordering::SeqCst) == 1).await;
    cap.rings.lock().unwrap()[0].set_error(); // device unplugged
    until("reopen after backoff", || cap.starts.load(Ordering::SeqCst) == 2).await;
    until("old stream dropped", || cap.live.load(Ordering::SeqCst) == 1).await;
    // Hiding still stops the reopened stream.
    st.widgets.visible(&a, &[]);
    until("stop", || cap.live.load(Ordering::SeqCst) == 0).await;
}

#[tokio::test]
async fn default_device_change_triggers_reopen() {
    let d = tempfile::tempdir().unwrap();
    let st = state(d.path());
    let cap = FakeCapture::new(false, false);
    st.widgets.set_visualizer_capture(cap.clone());
    let (a, _rx) = session(&st);
    st.widgets.visible(&a, &[VIZ.into()]);
    until("first capture", || cap.starts.load(Ordering::SeqCst) == 1).await;
    *cap.device.lock().unwrap() = "headphones".into();
    until("reopen on new device", || cap.starts.load(Ordering::SeqCst) == 2).await;
}

#[tokio::test]
async fn hiding_visualizer_clears_pending_frame() {
    let d = tempfile::tempdir().unwrap();
    let st = state(d.path());
    let (a, _rx) = session(&st);
    st.widgets.visible(&a, &[VIZ.into()]);
    a.send_frame(vec![0x56, 1]);
    st.widgets.visible(&a, &["home/3,0".into()]);
    assert!(a.take_frame().is_none());
}

/// A lyrics card draws the track's position and art: on screen it gets now-playing data under its
/// own id, like a now-playing card.
#[tokio::test(start_paused = true)]
async fn lyrics_card_gets_now_playing_data() {
    let d = tempfile::tempdir().unwrap();
    let st = state(d.path());
    let media = Arc::new(FakeMedia { info: Mutex::new(Some(track(2000, Some(png(&[[40, 200, 40]]))))), changed: Arc::default() });
    st.widgets.add_source(Box::new(NowPlaying::new(media.clone())));
    let (a, mut rx_a) = session(&st);
    st.widgets.visible(&a, &["home/4,0".into()]);
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let got = widgets_for(&drain(&mut rx_a), "home/4,0");
    assert!(!got.is_empty(), "lyrics card gets now-playing data");
    assert_eq!(got[0]["title"], "Song");
    assert!(got[0]["art"].is_string());
    // A plain press on it is an ordinary tile press (the client opens the lyrics screen).
    assert_eq!(st.widgets.press(&a, "home/4,0", None, PressKind::Tap), WidgetPress::NotWidget);
}
