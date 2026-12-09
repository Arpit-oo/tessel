//! Lyrics for the current track, from LRCLIB (`GET {base}/api/get`). Sessions on the lyrics screen
//! send `lyrics_sub`; each gets a `lyrics` message on subscribe and on every track change.
//!
//! The host passes LRCLIB's raw `syncedLyrics` / `plainLyrics` text on; the client parses the LRC.
//! `ok` and `none` results are cached (last 50 tracks); `error` (unreachable, timeout, 5xx) is
//! not, so a later subscribe retries it. With `[lyrics] enabled = false` nothing is requested.
use crate::app::{AppState, Session};
use crate::protocol::ServerMsg;
use serde::Serialize;
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::time::Duration;

pub const DEFAULT_BASE: &str = "https://lrclib.net";
/// Longest wait for LRCLIB.
pub const TIMEOUT: Duration = Duration::from_secs(6);
/// Tracks kept in memory.
const CACHE_SIZE: usize = 50;
/// A subscriber that has heard nothing this long after subscribing (no media data ever arrived)
/// is told there is nothing, so the lyrics screen never waits forever.
const NO_DATA_AFTER: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Ok,
    None,
    Disabled,
    Error,
}

/// What a `lyrics` message carries.
#[derive(Debug, Clone, PartialEq)]
struct Found {
    track_key: String,
    synced: Option<String>,
    plain: Option<String>,
    status: Status,
}

impl Found {
    fn empty(track_key: &str, status: Status) -> Self {
        Self { track_key: track_key.into(), synced: None, plain: None, status }
    }
    fn message(&self) -> ServerMsg {
        ServerMsg::Lyrics {
            track_key: self.track_key.clone(),
            synced: self.synced.clone(),
            plain: self.plain.clone(),
            status: self.status,
        }
    }
}

#[derive(Default)]
struct State {
    /// Track the newest `now_playing` value described, and its result once known.
    key: Option<String>,
    result: Option<Found>,
    /// Subscribed sessions and the track key each last received.
    subs: HashMap<u64, Option<String>>,
    /// Newest last, at most [`CACHE_SIZE`]; only `ok` and `none` results.
    cache: VecDeque<Found>,
}

pub struct Lyrics {
    state: Mutex<State>,
    base: RwLock<String>,
    timeout: RwLock<Duration>,
    client: OnceLock<reqwest::Client>,
}

impl Default for Lyrics {
    fn default() -> Self {
        Self {
            state: Mutex::default(),
            base: RwLock::new(DEFAULT_BASE.into()),
            timeout: RwLock::new(TIMEOUT),
            client: OnceLock::new(),
        }
    }
}

impl Lyrics {
    /// Point at another LRCLIB-compatible server (tests).
    pub fn set_base_url(&self, base: &str) {
        *self.base.write().unwrap() = base.trim_end_matches('/').to_string();
    }

    /// Replace the request timeout (tests).
    pub fn set_timeout(&self, t: Duration) {
        *self.timeout.write().unwrap() = t;
    }

    fn client(&self) -> &reqwest::Client {
        self.client.get_or_init(|| {
            reqwest::Client::builder()
                .user_agent(format!("Tessel/{} (+https://github.com/Arpit-oo/tessel)", env!("CARGO_PKG_VERSION")))
                .build()
                .expect("http client")
        })
    }
}

/// The track a `now_playing` widget value describes.
struct Track {
    key: String,
    title: String,
    artist: String,
    album: String,
    dur_s: u64,
}

fn track_of(np: &Value) -> Track {
    let s = |k: &str| np.get(k).and_then(Value::as_str).unwrap_or("").trim().to_string();
    let dur_s = (np.get("dur_ms").and_then(Value::as_u64).unwrap_or(0) + 500) / 1000;
    let (title, artist, album) = (s("title"), s("artist"), s("album"));
    Track { key: format!("{artist}\u{1f}{title}\u{1f}{dur_s}"), title, artist, album, dur_s }
}

fn enabled(st: &AppState) -> bool {
    st.config.load().global.lyrics.enabled
}

/// A session opened or closed the lyrics screen.
pub fn subscribe(st: &Arc<AppState>, sess: &Session, on: bool) {
    st.widgets.lyrics_demand(sess.id, on);
    if !on {
        st.lyrics.state.lock().unwrap().subs.remove(&sess.id);
        return;
    }
    st.lyrics.state.lock().unwrap().subs.insert(sess.id, None);
    match st.widgets.cached_now_playing() {
        // The source is already running: its value is current. Retry an earlier error.
        Some(np) => track_changed(st, &np, true),
        None => {
            // The source starts now and reports within a poll; until then say what we know.
            if !enabled(st) {
                send_to(st, sess.id, &Found::empty("", Status::Disabled));
            }
            let (st, id) = (st.clone(), sess.id);
            tokio::spawn(async move {
                tokio::time::sleep(NO_DATA_AFTER).await;
                let silent = st.lyrics.state.lock().unwrap().subs.get(&id) == Some(&None);
                if silent {
                    send_to(&st, id, &Found::empty("", Status::None));
                }
            });
        }
    }
}

/// The session's WebSocket ended.
pub fn session_ended(st: &AppState, sess: &Session) {
    st.lyrics.state.lock().unwrap().subs.remove(&sess.id);
}

/// A fresh `now_playing` value. Does nothing while the track is the one already handled, except
/// finishing a delivery a new subscriber is waiting for (and, with `retry`, redoing an error).
pub fn track_changed(st: &Arc<AppState>, np: &Value, retry: bool) {
    // Song info goes to LRCLIB only for someone on the lyrics screen; `subscribe` calls this again.
    if st.lyrics.state.lock().unwrap().subs.is_empty() {
        return;
    }
    let t = track_of(np);
    let on = enabled(st);
    let fetch = {
        let mut s = st.lyrics.state.lock().unwrap();
        if s.key.as_deref() == Some(t.key.as_str()) {
            let again = match s.result.as_ref().map(|r| r.status) {
                None => return, // fetch in flight; it delivers when done
                Some(Status::Error) => retry && on,
                Some(Status::Disabled) => on,
                Some(Status::Ok | Status::None) => !on,
            };
            if !again {
                let r = s.result.clone().unwrap();
                drop(s);
                return deliver(st, &r);
            }
        }
        s.key = Some(t.key.clone());
        s.result = None;
        let settled = if !on {
            Some(Found::empty(&t.key, Status::Disabled))
        } else if t.title.is_empty() {
            Some(Found::empty(&t.key, Status::None))
        } else if let Some(i) = s.cache.iter().position(|f| f.track_key == t.key) {
            let f = s.cache.remove(i).unwrap();
            s.cache.push_back(f.clone());
            Some(f)
        } else {
            None
        };
        match settled {
            Some(f) => {
                s.result = Some(f.clone());
                drop(s);
                return deliver(st, &f);
            }
            None => t,
        }
    };
    let st = st.clone();
    tokio::spawn(async move {
        let found = match fetch_lrclib(&st.lyrics, &fetch).await {
            Ok(Some((synced, plain))) => Found { track_key: fetch.key.clone(), synced, plain, status: Status::Ok },
            Ok(None) => Found::empty(&fetch.key, Status::None),
            Err(e) => {
                tracing::debug!("lyrics for {:?}: {e}", fetch.title);
                Found::empty(&fetch.key, Status::Error)
            }
        };
        {
            let mut s = st.lyrics.state.lock().unwrap();
            if found.status != Status::Error {
                s.cache.retain(|f| f.track_key != found.track_key);
                s.cache.push_back(found.clone());
                while s.cache.len() > CACHE_SIZE {
                    s.cache.pop_front();
                }
            }
            if s.key.as_deref() != Some(found.track_key.as_str()) {
                return; // the track changed meanwhile: nobody wants these lines now
            }
            s.result = Some(found.clone());
        }
        deliver(&st, &found);
    });
}

/// Send `found` to each subscriber that has not got this track yet.
fn deliver(st: &AppState, found: &Found) {
    let ids: Vec<u64> = {
        let mut s = st.lyrics.state.lock().unwrap();
        s.subs
            .iter_mut()
            .filter(|(_, last)| last.as_deref() != Some(found.track_key.as_str()))
            .map(|(id, last)| {
                *last = Some(found.track_key.clone());
                *id
            })
            .collect()
    };
    for id in ids {
        if let Some(sess) = st.sessions.lock().unwrap().get(&id).cloned() {
            sess.send(found.message());
        }
    }
}

fn send_to(st: &AppState, id: u64, found: &Found) {
    if let Some(last) = st.lyrics.state.lock().unwrap().subs.get_mut(&id) {
        *last = Some(found.track_key.clone());
    }
    if let Some(sess) = st.sessions.lock().unwrap().get(&id).cloned() {
        sess.send(found.message());
    }
}

/// `Ok(None)`: LRCLIB has no lyrics for it. `Err`: unreachable, timed out or a server error.
async fn fetch_lrclib(l: &Lyrics, t: &Track) -> anyhow::Result<Option<(Option<String>, Option<String>)>> {
    let base = l.base.read().unwrap().clone();
    let timeout = *l.timeout.read().unwrap();
    let mut q = vec![("artist_name", t.artist.clone()), ("track_name", t.title.clone())];
    if !t.album.is_empty() {
        q.push(("album_name", t.album.clone()));
    }
    if t.dur_s > 0 {
        q.push(("duration", t.dur_s.to_string()));
    }
    let get = |q: &[(&str, String)]| l.client().get(format!("{base}/api/get")).query(q).timeout(timeout).send();
    let mut res = get(&q).await?;
    // LRCLIB may reject or miss a query with album/duration that differ from its record: retry once
    // with just artist and title.
    if q.len() > 2 && matches!(res.status(), reqwest::StatusCode::NOT_FOUND | reqwest::StatusCode::BAD_REQUEST) {
        res = get(&q[..2]).await?;
    }
    let status = res.status();
    if status == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !status.is_success() {
        anyhow::bail!("lrclib answered {status}");
    }
    let v: Value = res.json().await?;
    let text = |k: &str| v.get(k).and_then(Value::as_str).filter(|s| !s.trim().is_empty()).map(str::to_string);
    let (synced, plain) = (text("syncedLyrics"), text("plainLyrics"));
    Ok((synced.is_some() || plain.is_some()).then_some((synced, plain)))
}
