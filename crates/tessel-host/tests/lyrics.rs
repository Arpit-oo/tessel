//! Lyrics service: LRCLIB is replaced by a mock axum server on 127.0.0.1 (the real lrclib.net is
//! never called), now playing by a fake media source.
use axum::{extract::State, http::StatusCode, response::IntoResponse, routing::get, Json, Router};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tessel_host::app::{AppState, Session};
use tessel_host::devices::DeviceId;
use tessel_host::protocol::Out;
use tessel_host::widgets::now_playing::{MediaInfo, MediaSource, NowPlaying};
use tessel_host::widgets::BoxFut;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::sync::Notify;

#[derive(Default)]
struct Mock {
    hits: AtomicUsize,
    last: Mutex<Option<(HashMap<String, String>, String)>>,
}

async fn api_get(
    State(m): State<Arc<Mock>>,
    axum::extract::Query(q): axum::extract::Query<HashMap<String, String>>,
    headers: axum::http::HeaderMap,
) -> axum::response::Response {
    m.hits.fetch_add(1, Ordering::SeqCst);
    let ua = headers.get("user-agent").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    let artist = q.get("artist_name").cloned().unwrap_or_default();
    let q2 = q.clone();
    *m.last.lock().unwrap() = Some((q, ua));
    match artist.as_str() {
        "Missing" => StatusCode::NOT_FOUND.into_response(),
        "Broken" => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        "Slow" => {
            tokio::time::sleep(Duration::from_secs(3)).await;
            Json(json!({"syncedLyrics": "[00:01.00]late"})).into_response()
        }
        "NoAlbum" if q2.contains_key("album_name") => StatusCode::NOT_FOUND.into_response(),
        "Plain" => Json(json!({"syncedLyrics": null, "plainLyrics": "just words"})).into_response(),
        _ => Json(json!({"syncedLyrics": "[00:01.00]hello", "plainLyrics": "hello"})).into_response(),
    }
}

async fn mock() -> (String, Arc<Mock>) {
    let m = Arc::new(Mock::default());
    let app = Router::new().route("/api/get", get(api_get)).with_state(m.clone());
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    (url, m)
}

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

fn song(artist: &str, title: &str) -> MediaInfo {
    MediaInfo {
        title: title.into(),
        artist: artist.into(),
        album: "Record".into(),
        playing: true,
        pos_ms: 0,
        dur_ms: 200_400,
        art: None,
    }
}

struct Rig {
    st: Arc<AppState>,
    media: Arc<FakeMedia>,
    mock: Arc<Mock>,
    sess: Arc<Session>,
    rx: UnboundedReceiver<Out>,
    _dir: tempfile::TempDir,
}

async fn rig(toml: &str, first: Option<MediaInfo>) -> Rig {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("profiles")).unwrap();
    std::fs::write(dir.path().join("tessel.toml"), toml).unwrap();
    std::fs::write(dir.path().join("profiles/home.toml"), "name = \"Home\"\ngrid = { cols = 2, rows = 1 }\n").unwrap();
    let cfg = tessel_core::load_dir(dir.path()).unwrap();
    let st = AppState::new(dir.path().to_path_buf(), cfg, None).unwrap();
    let (url, mock) = mock().await;
    st.lyrics.set_base_url(&url);
    st.lyrics.set_timeout(Duration::from_millis(300));
    let media = Arc::new(FakeMedia { info: Mutex::new(first), changed: Arc::default() });
    st.widgets.add_source(Box::new(NowPlaying::new(media.clone()).with_store(st.art.clone())));
    let (sess, rx) = st.add_session(DeviceId("phone".into()));
    Rig { st, media, mock, sess, rx, _dir: dir }
}

impl Rig {
    /// Next `lyrics` message, or `None` if none arrives within `ms`.
    async fn lyrics(&mut self, ms: u64) -> Option<Value> {
        let end = tokio::time::Instant::now() + Duration::from_millis(ms);
        loop {
            let left = end.checked_duration_since(tokio::time::Instant::now())?;
            match tokio::time::timeout(left, self.rx.recv()).await {
                Ok(Some(Out::Text(t))) => {
                    let v: Value = serde_json::from_str(&t).unwrap();
                    if v["t"] == "lyrics" {
                        return Some(v);
                    }
                }
                Ok(Some(_)) => {}
                _ => return None,
            }
        }
    }
    fn sub(&self, on: bool) {
        tessel_host::lyrics::subscribe(&self.st, &self.sess, on);
    }
    fn set(&self, m: MediaInfo) {
        *self.media.info.lock().unwrap() = Some(m);
        self.media.changed.notify_one();
    }
}

const ON: &str = "";
const KEY: &str = "Band\u{1f}Song\u{1f}200";

#[tokio::test]
async fn ok_sends_raw_lrc_and_plain_with_the_right_request() {
    let mut r = rig(ON, Some(song("Band", "Song"))).await;
    r.sub(true);
    let m = r.lyrics(3000).await.expect("lyrics message");
    assert_eq!(m["track_key"], KEY);
    assert_eq!((m["status"].as_str(), m["synced"].as_str(), m["plain"].as_str()), (Some("ok"), Some("[00:01.00]hello"), Some("hello")));
    let (q, ua) = r.mock.last.lock().unwrap().clone().unwrap();
    assert_eq!(q["artist_name"], "Band");
    assert_eq!(q["track_name"], "Song");
    assert_eq!(q["album_name"], "Record");
    assert_eq!(q["duration"], "200");
    assert_eq!(ua, format!("Tessel/{} (+https://github.com/Arpit-oo/tessel)", env!("CARGO_PKG_VERSION")));
}

#[tokio::test]
async fn plain_only_is_ok_with_no_synced() {
    let mut r = rig(ON, Some(song("Plain", "Song"))).await;
    r.sub(true);
    let m = r.lyrics(3000).await.unwrap();
    assert_eq!((m["status"].as_str(), m["synced"].is_null(), m["plain"].as_str()), (Some("ok"), true, Some("just words")));
}

#[tokio::test]
async fn not_found_is_none() {
    let mut r = rig(ON, Some(song("Missing", "Song"))).await;
    r.sub(true);
    let m = r.lyrics(3000).await.unwrap();
    assert_eq!(m["status"], "none");
    assert!(m["synced"].is_null() && m["plain"].is_null());
}

#[tokio::test]
async fn server_error_and_timeout_are_error() {
    let mut r = rig(ON, Some(song("Broken", "Song"))).await;
    r.sub(true);
    assert_eq!(r.lyrics(3000).await.unwrap()["status"], "error");
    r.set(song("Slow", "Song"));
    let m = r.lyrics(3000).await.expect("answers after the timeout, not after the slow reply");
    assert_eq!((m["status"].as_str(), m["track_key"].as_str()), (Some("error"), Some("Slow\u{1f}Song\u{1f}200")));
}

#[tokio::test]
async fn unreachable_is_error() {
    let mut r = rig(ON, Some(song("Band", "Song"))).await;
    r.st.lyrics.set_base_url("http://127.0.0.1:1");
    r.sub(true);
    assert_eq!(r.lyrics(3000).await.unwrap()["status"], "error");
}

#[tokio::test]
async fn disabled_sends_no_request() {
    let mut r = rig("[lyrics]\nenabled = false\n", Some(song("Band", "Song"))).await;
    r.sub(true);
    let m = r.lyrics(3000).await.unwrap();
    assert_eq!(m["status"], "disabled");
    r.set(song("Other", "Tune"));
    assert_eq!(r.lyrics(3000).await.unwrap()["status"], "disabled");
    assert_eq!(r.mock.hits.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn empty_title_is_none_without_a_request() {
    let mut r = rig(ON, Some(song("Band", ""))).await;
    r.sub(true);
    assert_eq!(r.lyrics(3000).await.unwrap()["status"], "none");
    assert_eq!(r.mock.hits.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn nothing_playing_is_none() {
    let mut r = rig(ON, None).await;
    r.sub(true);
    let m = r.lyrics(3000).await.unwrap();
    assert_eq!(m["status"], "none");
    assert_eq!(r.mock.hits.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn track_change_resends_and_cache_avoids_refetching() {
    let mut r = rig(ON, Some(song("Band", "Song"))).await;
    r.sub(true);
    assert_eq!(r.lyrics(3000).await.unwrap()["track_key"], KEY);
    // Position updates of the same track send nothing.
    let mut same = song("Band", "Song");
    same.pos_ms = 5000;
    r.set(same);
    assert!(r.lyrics(500).await.is_none());
    // New track: new message.
    r.set(song("Plain", "Next"));
    let m = r.lyrics(3000).await.unwrap();
    assert_eq!(m["track_key"], "Plain\u{1f}Next\u{1f}200");
    assert_eq!(r.mock.hits.load(Ordering::SeqCst), 2);
    // Back to the first: served from the cache.
    r.set(song("Band", "Song"));
    let m = r.lyrics(3000).await.unwrap();
    assert_eq!((m["track_key"].as_str(), m["status"].as_str()), (Some(KEY), Some("ok")));
    assert_eq!(r.mock.hits.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn late_reply_for_an_old_track_is_dropped() {
    let mut r = rig(ON, Some(song("Slow", "Song"))).await;
    r.st.lyrics.set_timeout(Duration::from_secs(5));
    r.sub(true);
    tokio::time::sleep(Duration::from_millis(300)).await; // the slow request is in flight
    r.set(song("Band", "Song"));
    let m = r.lyrics(3000).await.unwrap();
    assert_eq!(m["track_key"], KEY);
    assert!(r.lyrics(3500).await.is_none(), "the old track's lyrics never arrive");
}

#[tokio::test]
async fn subscribing_again_resends_current_and_unsubscribe_stops() {
    let mut r = rig(ON, Some(song("Band", "Song"))).await;
    r.sub(true);
    assert_eq!(r.lyrics(3000).await.unwrap()["status"], "ok");
    r.sub(true);
    assert_eq!(r.lyrics(3000).await.unwrap()["track_key"], KEY, "sent again on subscribe");
    r.sub(false);
    r.set(song("Plain", "Next"));
    assert!(r.lyrics(800).await.is_none());
}

#[tokio::test]
async fn error_is_retried_on_the_next_subscribe() {
    let mut r = rig(ON, Some(song("Band", "Song"))).await;
    r.st.lyrics.set_base_url("http://127.0.0.1:1");
    r.sub(true);
    assert_eq!(r.lyrics(3000).await.unwrap()["status"], "error");
    let (url, _) = (r.mock_url().await, ());
    r.st.lyrics.set_base_url(&url);
    r.sub(true);
    assert_eq!(r.lyrics(3000).await.unwrap()["status"], "ok");
}

impl Rig {
    async fn mock_url(&self) -> String {
        let (url, m) = mock().await;
        let _ = m; // the mock server keeps running without this handle
        url
    }
}

#[tokio::test]
async fn no_subscriber_means_no_request() {
    let mut r = rig(ON, Some(song("Band", "Song"))).await;
    // A now-playing tile is on screen, but nobody is on the lyrics screen.
    r.st.widgets.visible(&r.sess, &[tessel_host::widgets::NOW_PLAYING_FEED.into()]);
    tokio::time::sleep(Duration::from_millis(400)).await;
    r.set(song("Plain", "Next"));
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(r.mock.hits.load(Ordering::SeqCst), 0);
    // Opening the lyrics screen fetches the current track.
    r.sub(true);
    assert_eq!(r.lyrics(3000).await.unwrap()["track_key"], "Plain\u{1f}Next\u{1f}200");
    assert_eq!(r.mock.hits.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn retries_without_album_and_duration() {
    let mut r = rig(ON, Some(song("NoAlbum", "Song"))).await;
    r.sub(true);
    let m = r.lyrics(3000).await.unwrap();
    assert_eq!(m["status"], "ok");
    assert_eq!(r.mock.hits.load(Ordering::SeqCst), 2);
    let (q, _) = r.mock.last.lock().unwrap().clone().unwrap();
    assert!(!q.contains_key("album_name") && !q.contains_key("duration"));
}
