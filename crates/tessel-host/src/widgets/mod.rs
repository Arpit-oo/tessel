//! Live widget data (now playing, volume, gauges, timers) pushed to the devices that show it.
//!
//! The client reports which widget tiles are on screen with `Visible` (plus, optionally, the
//! [`NOW_PLAYING_FEED`] subscription for album-art looks). A [`WidgetSource`] runs
//! only while at least one session shows a tile of its kind; each changed value goes out as
//! `Widget{tile,data}` to exactly the sessions showing that tile. Timers are per tile and keep
//! ticking while any is running, visible or not, so they can announce when they finish.
//!
//! Everything OS-specific (SMTC, Core Audio) sits behind a trait with a fake in the tests.
pub mod gauges;
pub mod now_playing;
pub mod timer;
pub mod visualizer;
pub mod volume;

pub use now_playing::palette_from_image;

use crate::app::{AppState, Session};
use crate::protocol::{PressKind, ServerMsg};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::Duration;
use tessel_core::config::{Action, MediaCmd, WidgetKind};
use tessel_core::{tile_by_id, Config, NavState};
use timer::{Preset, TimerCfg, Timers, CLOCK_FACE_TIMER};
use tokio::sync::Notify;
use tokio::task::AbortHandle;
use volume::{VolumeControl, VolumeSource};

pub type BoxFut<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Produces the data for every tile of one widget kind.
pub trait WidgetSource: Send + 'static {
    /// The widget kind this feeds, as written in config (`"now_playing"`, `"gauge"`, ...).
    fn kind(&self) -> &'static str;
    /// Current data, or `None` when it can't be read right now (nothing is sent).
    fn poll(&mut self) -> BoxFut<'_, Option<Value>>;
    fn interval(&self) -> Duration {
        Duration::from_secs(1)
    }
    /// Notified when the data changed between polls (an SMTC event, a volume change we made).
    fn changed(&self) -> Option<Arc<Notify>> {
        None
    }
}

/// Config name of a widget kind.
pub fn kind_name(k: &WidgetKind) -> &'static str {
    match k {
        WidgetKind::NowPlaying => "now_playing",
        WidgetKind::Clock { .. } => "clock",
        WidgetKind::Visualizer { .. } => "visualizer",
        WidgetKind::Volume => "volume",
        WidgetKind::Gauge { .. } => "gauge",
        WidgetKind::Timer { .. } => "timer",
        WidgetKind::Lyrics { .. } => "lyrics",
        WidgetKind::LifeWeeks { .. } => "life_weeks",
    }
}

/// Reserved `Visible` entry: "send me now-playing data" without a now-playing tile on screen
/// (the album-art wallpaper or accent). Data arrives as `Widget { tile: "@now_playing", .. }`.
/// It is a subscription only: it can't be pressed or slid.
pub const NOW_PLAYING_FEED: &str = "@now_playing";

/// Widget sub-targets a client may append to a tile id as `"<tile>#<sub>"`: now playing's
/// buttons, volume's mute, and a timer's preset chips (see [`Preset::from_sub`]).
pub const SUB_TARGETS: [&str; 9] = ["prev", "play", "next", "mute", "m1", "m5", "m10", "m25", "sw"];

/// Suffix of a clock card's timer face: `"<clock tile>#timer"` is shown, pressed and fed like a
/// timer tile of its own (starting as [`CLOCK_FACE_TIMER`]).
pub const CLOCK_FACE: &str = "#timer";

/// The widget behind a `Visible` or press id: a tile's widget, or a clock card's timer face.
fn widget_at(cfg: &Config, device: &str, nav: &NavState, id: &str) -> Option<WidgetKind> {
    if let Some(clock) = id.strip_suffix(CLOCK_FACE) {
        return match tile_by_id(cfg, device, nav, clock)?.widget {
            Some(WidgetKind::Clock { .. }) => {
                Some(WidgetKind::Timer { minutes: CLOCK_FACE_TIMER.minutes, mode: CLOCK_FACE_TIMER.mode })
            }
            _ => None,
        };
    }
    tile_by_id(cfg, device, nav, id)?.widget.clone()
}

/// A timer widget's settings.
fn timer_cfg(k: &WidgetKind) -> Option<TimerCfg> {
    match *k {
        WidgetKind::Timer { minutes, mode } => Some(TimerCfg { minutes, mode }),
        _ => None,
    }
}

/// What a press on a widget tile turned into.
#[derive(Debug, Clone, PartialEq)]
pub enum WidgetPress {
    /// Not a widget press; handle it as an ordinary tile press.
    NotWidget,
    /// The widget handled it.
    Handled,
    /// Run this action through the normal action path (now playing → media keys).
    Run(Action),
    /// A sub-target the widget doesn't have; ignore it.
    Ignored,
}

/// Run a blocking OS API on its own thread with COM initialised (multithreaded apartment), never
/// on a tokio worker. `S` is per-thread state created on that thread, so COM objects never move.
///
/// Calls into other apps (SMTC) can hang for good. A call that takes longer than the timeout
/// fails with [`ComTimeout`]; the stuck thread is abandoned (leaked) and later calls go to a fresh
/// thread with freshly created state.
pub struct ComWorker<S> {
    name: String,
    init: Arc<dyn Fn() -> S + Send + Sync>,
    timeout: Duration,
    tx: Mutex<Arc<std::sync::mpsc::Sender<Job<S>>>>,
    /// A timeout was logged and no call has succeeded since.
    warned: std::sync::atomic::AtomicBool,
}

type Job<S> = Box<dyn FnOnce(&mut S) + Send>;

/// Real OS calls get this long before their worker is replaced.
pub const COM_TIMEOUT: Duration = Duration::from_secs(3);

/// A [`ComWorker`] call didn't finish in time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ComTimeout;

impl std::fmt::Display for ComTimeout {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("OS call timed out; restarted its worker thread")
    }
}
impl std::error::Error for ComTimeout {}

impl<S: 'static> ComWorker<S> {
    pub fn spawn(name: &str, timeout: Duration, init: impl Fn() -> S + Send + Sync + 'static) -> std::io::Result<Self> {
        let init: Arc<dyn Fn() -> S + Send + Sync> = Arc::new(init);
        let tx = Self::start(name, init.clone())?;
        Ok(Self { name: name.into(), init, timeout, tx: Mutex::new(Arc::new(tx)), warned: false.into() })
    }

    fn start(name: &str, init: Arc<dyn Fn() -> S + Send + Sync>) -> std::io::Result<std::sync::mpsc::Sender<Job<S>>> {
        let (tx, rx) = std::sync::mpsc::channel::<Job<S>>();
        std::thread::Builder::new().name(name.into()).spawn(move || {
            #[cfg(windows)]
            // SAFETY: plain COM initialisation for this thread; balanced below.
            let com = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
            {
                let mut state = init();
                while let Ok(job) = rx.recv() {
                    job(&mut state);
                }
            } // drop COM objects before uninitialising
            #[cfg(windows)]
            if com.is_ok() {
                // SAFETY: matches the successful CoInitializeEx above, on the same thread.
                unsafe { windows::Win32::System::Com::CoUninitialize() };
            }
        })?;
        Ok(tx)
    }

    pub async fn run<R: Send + 'static>(&self, f: impl FnOnce(&mut S) -> R + Send + 'static) -> anyhow::Result<R> {
        let (reply, rx) = tokio::sync::oneshot::channel();
        let tx = self.tx.lock().unwrap().clone();
        tx.send(Box::new(move |s| {
            let _ = reply.send(f(s));
        }))
        .map_err(|_| anyhow::anyhow!("worker thread stopped"))?;
        match tokio::time::timeout(self.timeout, rx).await {
            Ok(r) => {
                self.warned.store(false, std::sync::atomic::Ordering::Relaxed);
                r.map_err(|_| anyhow::anyhow!("worker thread dropped the request"))
            }
            Err(_) => {
                let mut cur = self.tx.lock().unwrap();
                if Arc::ptr_eq(&cur, &tx) {
                    if !self.warned.swap(true, std::sync::atomic::Ordering::Relaxed) {
                        tracing::warn!("{} call timed out after {:?}; starting a fresh worker thread", self.name, self.timeout);
                    }
                    // Concurrent callers stuck on the same thread replace it only once.
                    *cur = Arc::new(Self::start(&self.name, self.init.clone())?);
                }
                Err(ComTimeout.into())
            }
        }
    }
}

/// Logs the first failure of a streak, then stays quiet until a success.
#[derive(Default)]
pub(crate) struct LogOnce(bool);

impl LogOnce {
    pub(crate) fn fail(&mut self, what: &str, e: impl std::fmt::Display) {
        if !self.0 {
            tracing::warn!("{what}: {e}");
            self.0 = true;
        }
    }
    pub(crate) fn ok(&mut self) {
        self.0 = false;
    }
}

/// Wall-clock milliseconds since the Unix epoch (timers are persisted in wall time).
pub type Clock = Arc<dyn Fn() -> u64 + Send + Sync>;

fn system_clock() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

struct VolumeHandle {
    ctl: Arc<dyn VolumeControl>,
    /// Makes the volume source re-poll at once.
    changed: Arc<Notify>,
    /// Latest slider level for the writer task; started on the first drag.
    level: Option<tokio::sync::watch::Sender<f32>>,
}

/// A widget tile a session has on screen.
#[derive(Debug, Clone)]
struct View {
    tile: String,
    kind: WidgetKind,
}

struct Slot {
    source: Arc<tokio::sync::Mutex<Box<dyn WidgetSource>>>,
    /// Last value polled, sent at once to sessions that start showing the kind.
    last: Arc<Mutex<Option<Value>>>,
    /// Bumped when the task stops, so a task aborted mid-poll can't write a stale `last`.
    generation: Arc<std::sync::atomic::AtomicU64>,
    task: Option<AbortHandle>,
}

#[derive(Default)]
struct Inner {
    state: OnceLock<Weak<AppState>>,
    sources: Mutex<HashMap<&'static str, Slot>>,
    /// Widget tiles on screen, by session id.
    views: Mutex<HashMap<u64, Vec<View>>>,
    volume: Mutex<Option<VolumeHandle>>,
    timers: Mutex<Option<Timers>>,
    timer_task: Mutex<Option<AbortHandle>>,
    /// Last timer value sent per tile.
    timer_last: Mutex<HashMap<String, Value>>,
    /// Album-art hash each (session, tile) already has, so `art` is sent only when it changes.
    sent_art: Mutex<HashMap<(u64, String), String>>,
    clock: Mutex<Option<Clock>>,
    /// Sessions on the lyrics screen: they need now-playing data without a now-playing tile.
    lyrics_demand: Mutex<HashSet<u64>>,
    viz: Mutex<Viz>,
}

/// The visualizer: audio capture plus the task that turns it into frames.
#[derive(Default)]
struct Viz {
    capture: Option<Arc<dyn visualizer::Capture>>,
    task: Option<AbortHandle>,
    /// The capture could not start; it is tried again the next time visibility changes.
    failed: Arc<std::sync::atomic::AtomicBool>,
}

/// Runs widget sources and timers; one per [`AppState`].
#[derive(Default)]
pub struct Manager {
    inner: Arc<Inner>,
}

impl Manager {
    pub fn new() -> Self {
        Self::default()
    }

    /// Connect to the app state and load persisted timers from `<config dir>/timers.toml`.
    pub(crate) fn bind(&self, st: &Arc<AppState>) {
        let _ = self.inner.state.set(Arc::downgrade(st));
        *self.inner.timers.lock().unwrap() = Some(Timers::load(&st.config_dir.join("timers.toml")));
        if tokio::runtime::Handle::try_current().is_ok() {
            self.inner.reconcile(); // a timer left running before a restart keeps ticking
        }
    }

    /// Add a source. It starts the next time a session shows its kind.
    pub fn add_source(&self, src: Box<dyn WidgetSource>) {
        let kind = src.kind();
        let slot = Slot { source: Arc::new(tokio::sync::Mutex::new(src)), last: Arc::default(), generation: Arc::default(), task: None };
        if let Some(old) = self.inner.sources.lock().unwrap().insert(kind, slot) {
            if let Some(t) = old.task {
                t.abort();
            }
        }
        self.inner.reconcile();
    }

    /// Volume source plus the control `Slider` and `#mute` use.
    pub fn install_volume(&self, ctl: Arc<dyn VolumeControl>) {
        let changed = Arc::new(Notify::new());
        *self.inner.volume.lock().unwrap() = Some(VolumeHandle { ctl: ctl.clone(), changed: changed.clone(), level: None });
        self.add_source(Box::new(VolumeSource::new(ctl, changed)));
    }

    /// Audio capture the visualizer uses. It runs only while some session shows a visualizer tile.
    pub fn set_visualizer_capture(&self, capture: Arc<dyn visualizer::Capture>) {
        self.inner.viz.lock().unwrap().capture = Some(capture);
        self.inner.reconcile();
    }

    /// Forget timers whose tile is no longer in `cfg` (moved without an `id`, or deleted), so an
    /// orphaned stopwatch can't keep the tick running and an orphaned countdown can't buzz.
    /// A clock face's timer (`"<tile>#timer"`) goes with its clock tile.
    pub fn prune_timers(&self, cfg: &Config) {
        let keys = tessel_core::layout::all_tile_keys(cfg);
        let gone = self.inner.timers.lock().unwrap().as_mut().map_or(0, |t| {
            t.retain(|k| keys.contains(k.strip_suffix(CLOCK_FACE).unwrap_or(k)))
        });
        if gone > 0 {
            tracing::info!("dropped {gone} timer(s) of tiles no longer in the config");
            self.inner.timer_last.lock().unwrap().retain(|k, _| keys.contains(k.strip_suffix(CLOCK_FACE).unwrap_or(k)));
            self.inner.reconcile();
        }
    }

    /// Whether the 1 Hz timer task runs (tests): only while some timer runs.
    pub fn timers_ticking(&self) -> bool {
        self.inner.timer_task.lock().unwrap().is_some()
    }

    /// Replace the wall clock timers use (tests).
    pub fn set_clock(&self, clock: Clock) {
        *self.inner.clock.lock().unwrap() = Some(clock);
    }

    /// The session now shows exactly these tiles. Non-widget tiles are ignored.
    pub fn visible(&self, sess: &Session, tiles: &[String]) {
        let Some(st) = self.inner.app() else { return };
        let views: Vec<View> = {
            let cfg = st.config.load();
            let device = st.session_device_name(sess);
            let nav = sess.nav.lock().unwrap();
            tiles
                .iter()
                .filter_map(|id| {
                    if id == NOW_PLAYING_FEED {
                        return Some(View { tile: id.clone(), kind: WidgetKind::NowPlaying });
                    }
                    let kind = match widget_at(&cfg, &device, &nav, id)? {
                        // A lyrics card draws now-playing data (position, art); its lyrics come
                        // through `lyrics_sub` like the lyrics screen's.
                        WidgetKind::Lyrics { .. } => WidgetKind::NowPlaying,
                        k => k,
                    };
                    Some(View { tile: id.clone(), kind })
                })
                .collect()
        };
        let before: HashSet<String> = self
            .inner
            .views
            .lock()
            .unwrap()
            .insert(sess.id, views.clone())
            .unwrap_or_default()
            .into_iter()
            .map(|v| v.tile)
            .collect();
        // Art is resent when a tile comes back: the client may have dropped it meanwhile.
        self.inner.sent_art.lock().unwrap().retain(|(s, t), _| *s != sess.id || views.iter().any(|v| &v.tile == t));
        for v in views.iter().filter(|v| !before.contains(&v.tile)) {
            if let Some(tc) = timer_cfg(&v.kind) {
                let data = self.inner.timer_value(&v.tile, tc);
                self.inner.timer_last.lock().unwrap().insert(v.tile.clone(), data.clone());
                self.inner.send(sess, &v.tile, data);
            } else if let Some(data) = self.inner.cached(kind_name(&v.kind)) {
                self.inner.send(sess, &v.tile, data);
            }
        }
        if !views.iter().any(|v| matches!(v.kind, WidgetKind::Visualizer { .. })) {
            sess.take_frame(); // a stale frame must not reach a screen without the visualizer
        }
        self.inner.reconcile();
    }

    pub fn session_ended(&self, sess: &Session) {
        self.inner.views.lock().unwrap().remove(&sess.id);
        self.inner.sent_art.lock().unwrap().retain(|(s, _), _| *s != sess.id);
        self.inner.lyrics_demand.lock().unwrap().remove(&sess.id);
        self.inner.reconcile();
    }

    /// A session on the lyrics screen keeps the now-playing source running (or stops asking).
    pub(crate) fn lyrics_demand(&self, session: u64, on: bool) {
        {
            let mut d = self.inner.lyrics_demand.lock().unwrap();
            if on {
                d.insert(session);
            } else {
                d.remove(&session);
            }
        }
        self.inner.reconcile();
    }

    /// The last now-playing value polled, while the source runs.
    pub(crate) fn cached_now_playing(&self) -> Option<Value> {
        self.inner.cached("now_playing")
    }

    /// Slider drag on a tile the session shows. Volume level is clamped to 0..1.
    pub fn slider(&self, sess: &Session, tile: &str, value: f32) {
        if !value.is_finite() || self.inner.view_kind(sess.id, tile) != Some(WidgetKind::Volume) {
            return;
        }
        let level = value.clamp(0.0, 1.0);
        let mut vol = self.inner.volume.lock().unwrap();
        let Some(h) = vol.as_mut() else { return };
        match &h.level {
            Some(tx) => {
                let _ = tx.send(level);
            }
            None => {
                // One writer applies levels in order and skips stale ones during a fast drag.
                let (tx, mut rx) = tokio::sync::watch::channel(level);
                let (ctl, changed) = (h.ctl.clone(), h.changed.clone());
                tokio::spawn(async move {
                    loop {
                        let l = *rx.borrow_and_update();
                        match ctl.set_level(l).await {
                            Ok(()) => changed.notify_one(),
                            Err(e) => tracing::warn!("set volume: {e}"),
                        }
                        if rx.changed().await.is_err() {
                            return;
                        }
                    }
                });
                h.level = Some(tx);
            }
        }
    }

    /// A press on `tile` (optionally on a sub-target: the part after `#` in the client's tile id).
    ///
    /// - now playing: `#prev` / `#play` / `#next` taps become media keys.
    /// - volume: `#mute` tap toggles mute.
    /// - timer (or a clock card's `#timer` face): tap starts/pauses, long press resets; a preset
    ///   chip tap (`#m5`, `#sw`) picks the length or the stopwatch.
    pub fn press(&self, sess: &Session, tile: &str, sub: Option<&str>, kind: PressKind) -> WidgetPress {
        let Some(st) = self.inner.app() else { return WidgetPress::NotWidget };
        let widget = {
            let cfg = st.config.load();
            let device = st.session_device_name(sess);
            let nav = sess.nav.lock().unwrap();
            match widget_at(&cfg, &device, &nav, tile) {
                Some(w) => w,
                None if sub.is_some() || tile.ends_with(CLOCK_FACE) => return WidgetPress::Ignored,
                None => return WidgetPress::NotWidget,
            }
        };
        match (&widget, sub, kind) {
            (WidgetKind::NowPlaying, Some(s), PressKind::Tap) => match s {
                "prev" => WidgetPress::Run(Action::Media(MediaCmd::Prev)),
                "play" => WidgetPress::Run(Action::Media(MediaCmd::PlayPause)),
                "next" => WidgetPress::Run(Action::Media(MediaCmd::Next)),
                _ => WidgetPress::Ignored,
            },
            (WidgetKind::Volume, Some("mute"), PressKind::Tap) => {
                let handle = self.inner.volume.lock().unwrap().as_ref().map(|h| (h.ctl.clone(), h.changed.clone()));
                if let Some((ctl, changed)) = handle {
                    tokio::spawn(async move {
                        match ctl.toggle_mute().await {
                            Ok(()) => changed.notify_one(),
                            Err(e) => tracing::warn!("toggle mute: {e}"),
                        }
                    });
                }
                WidgetPress::Handled
            }
            (WidgetKind::Timer { minutes, mode }, None, PressKind::Tap | PressKind::Long) => {
                let tc = TimerCfg { minutes: *minutes, mode: *mode };
                let now = self.inner.now();
                if let Some(t) = self.inner.timers.lock().unwrap().as_mut() {
                    if kind == PressKind::Tap {
                        t.toggle(tile, tc, now);
                    } else {
                        t.reset(tile, tc);
                    }
                }
                self.inner.push_timer(tile, tc);
                self.inner.reconcile();
                WidgetPress::Handled
            }
            (WidgetKind::Timer { minutes, mode }, Some(s), PressKind::Tap) if Preset::from_sub(s).is_some() => {
                let tc = TimerCfg { minutes: *minutes, mode: *mode };
                if let (Some(p), Some(t)) = (Preset::from_sub(s), self.inner.timers.lock().unwrap().as_mut()) {
                    t.preset(tile, tc, p);
                }
                self.inner.push_timer(tile, tc);
                WidgetPress::Handled
            }
            (_, Some(_), _) => WidgetPress::Ignored,
            (_, None, _) => WidgetPress::NotWidget,
        }
    }
}

impl Inner {
    fn app(&self) -> Option<Arc<AppState>> {
        self.state.get()?.upgrade()
    }

    fn now(&self) -> u64 {
        match &*self.clock.lock().unwrap() {
            Some(c) => c(),
            None => system_clock(),
        }
    }

    fn view_kind(&self, session: u64, tile: &str) -> Option<WidgetKind> {
        let views = self.views.lock().unwrap();
        views.get(&session)?.iter().find(|v| v.tile == tile).map(|v| v.kind.clone())
    }

    fn cached(&self, kind: &str) -> Option<Value> {
        self.sources.lock().unwrap().get(kind)?.last.lock().unwrap().clone()
    }

    /// Send widget data to one session, leaving out album art it already has.
    fn send(&self, sess: &Session, tile: &str, mut data: Value) {
        if let Some(hash) = data.get("art_hash").and_then(Value::as_str).map(str::to_owned) {
            let key = (sess.id, tile.to_string());
            let mut sent = self.sent_art.lock().unwrap();
            if sent.get(&key) == Some(&hash) {
                if let Some(o) = data.as_object_mut() {
                    o.remove("art");
                }
            } else {
                sent.insert(key, hash);
            }
        }
        sess.send(ServerMsg::Widget { tile: tile.into(), data });
    }

    /// Send to every session showing a tile that matches `pred`.
    fn publish(&self, pred: impl Fn(&View) -> bool, data: &Value) {
        let Some(st) = self.app() else { return };
        let targets: Vec<(u64, String)> = self
            .views
            .lock()
            .unwrap()
            .iter()
            .flat_map(|(sid, vs)| vs.iter().filter(|v| pred(v)).map(|v| (*sid, v.tile.clone())))
            .collect();
        for (sid, tile) in targets {
            let sess = st.sessions.lock().unwrap().get(&sid).cloned();
            if let Some(sess) = sess {
                self.send(&sess, &tile, data.clone());
            }
        }
    }

    fn timer_value(&self, tile: &str, tc: TimerCfg) -> Value {
        let now = self.now();
        let timers = self.timers.lock().unwrap();
        let s = timers.as_ref().map(|t| t.state(tile, tc, now)).unwrap_or_else(|| timer::TimerState::idle(tc));
        serde_json::to_value(s).expect("timer state serializes")
    }

    /// Send a timer tile's state to its viewers if it changed.
    fn push_timer(&self, tile: &str, tc: TimerCfg) {
        let data = self.timer_value(tile, tc);
        if self.timer_last.lock().unwrap().insert(tile.to_string(), data.clone()).as_ref() == Some(&data) {
            return;
        }
        self.publish(|v| v.tile == tile, &data);
    }

    fn reconcile_viz(self: &Arc<Self>, wanted: bool) {
        let mut viz = self.viz.lock().unwrap();
        let failed = viz.failed.load(std::sync::atomic::Ordering::SeqCst);
        if wanted && viz.task.is_none() || wanted && failed {
            if let Some(t) = viz.task.take() {
                t.abort();
            }
            let Some(capture) = viz.capture.clone() else { return };
            viz.failed.store(false, std::sync::atomic::Ordering::SeqCst);
            viz.task = Some(tokio::spawn(run_visualizer(Arc::downgrade(self), capture, viz.failed.clone())).abort_handle());
        } else if !wanted {
            if let Some(t) = viz.task.take() {
                t.abort(); // dropping the task drops the capture guard, which stops the stream
            }
        }
    }

    /// Send a visualizer frame to every session showing a visualizer tile.
    fn publish_frame(&self, frame: &[u8]) {
        let Some(st) = self.app() else { return };
        let ids: Vec<u64> = self
            .views
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, vs)| vs.iter().any(|v| matches!(v.kind, WidgetKind::Visualizer { .. })))
            .map(|(sid, _)| *sid)
            .collect();
        for sid in ids {
            let sess = st.sessions.lock().unwrap().get(&sid).cloned();
            if let Some(sess) = sess {
                sess.send_frame(frame.to_vec());
            }
        }
    }

    /// Start sources whose kind is on screen somewhere and stop the rest; same for the timer tick.
    fn reconcile(self: &Arc<Self>) {
        let mut shown: HashSet<&'static str> =
            self.views.lock().unwrap().values().flatten().map(|v| kind_name(&v.kind)).collect();
        if !self.lyrics_demand.lock().unwrap().is_empty() {
            shown.insert("now_playing");
        }
        for (kind, slot) in self.sources.lock().unwrap().iter_mut() {
            let wanted = shown.contains(kind);
            if wanted && slot.task.is_none() {
                let me = Arc::downgrade(self);
                let (src, last, generation) = (slot.source.clone(), slot.last.clone(), slot.generation.clone());
                slot.task = Some(tokio::spawn(run_source(me, kind, src, last, generation)).abort_handle());
            } else if !wanted {
                if let Some(t) = slot.task.take() {
                    t.abort();
                    let mut last = slot.last.lock().unwrap();
                    slot.generation.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    *last = None; // stale by the time anyone looks again
                }
            }
        }
        self.reconcile_viz(shown.contains("visualizer"));
        let running = self.timers.lock().unwrap().as_ref().is_some_and(Timers::any_running);
        // Only a running timer changes by itself; a shown idle one is sent when shown or pressed.
        let mut task = self.timer_task.lock().unwrap();
        if running {
            if task.is_none() {
                *task = Some(tokio::spawn(run_timers(Arc::downgrade(self))).abort_handle());
            }
        } else if let Some(t) = task.take() {
            t.abort();
        }
    }
}

async fn run_source(
    inner: Weak<Inner>,
    kind: &'static str,
    src: Arc<tokio::sync::Mutex<Box<dyn WidgetSource>>>,
    last: Arc<Mutex<Option<Value>>>,
    generation: Arc<std::sync::atomic::AtomicU64>,
) {
    let mine = generation.load(std::sync::atomic::Ordering::SeqCst);
    let (every, changed) = {
        let s = src.lock().await;
        (s.interval(), s.changed())
    };
    let mut tick = tokio::time::interval(every);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        match &changed {
            Some(n) => tokio::select! {
                _ = tick.tick() => {}
                _ = n.notified() => {}
            },
            None => {
                tick.tick().await;
            }
        }
        let Some(v) = src.lock().await.poll().await else { continue };
        let Some(inner) = inner.upgrade() else { return };
        {
            let mut last = last.lock().unwrap();
            if generation.load(std::sync::atomic::Ordering::SeqCst) != mine {
                return; // stopped while polling
            }
            if last.as_ref() == Some(&v) {
                continue;
            }
            *last = Some(v.clone());
        }
        inner.publish(|view| kind_name(&view.kind) == kind, &v);
        if kind == "now_playing" {
            if let Some(st) = inner.app() {
                crate::lyrics::track_changed(&st, &v, false);
            }
        }
    }
}

/// Time between checks that the default output device is still the one being captured.
const DEVICE_CHECK_EVERY: Duration = Duration::from_secs(2);
/// Waits before reopening capture after the stream breaks; the last value repeats.
const REOPEN_BACKOFF: [Duration; 3] = [Duration::from_secs(1), Duration::from_secs(2), Duration::from_secs(5)];

/// Capture audio and publish a frame every [`visualizer::FRAME_EVERY`], or every
/// [`visualizer::SILENT_EVERY`] once the output has decayed to silence.
///
/// If the first start fails, `failed` is set and the task ends (retried on the next visibility
/// change). Once streaming, a stream error or a change of default output device drops the stream
/// and reopens it, backing off 1 s, 2 s, then 5 s between failed attempts. Runs until aborted.
async fn run_visualizer(inner: Weak<Inner>, capture: Arc<dyn visualizer::Capture>, failed: Arc<std::sync::atomic::AtomicBool>) {
    use visualizer::*;
    let analyzer = Analyzer::new();
    let mut smoother = Smoother::default();
    let mut samples = Vec::with_capacity(FFT_SIZE);
    let mut last_sent: Option<(bool, tokio::time::Instant)> = None;
    let mut first = true;
    let mut attempt = 0usize; // failed opens in the current streak
    loop {
        let ring = Ring::default();
        let device = capture.device_id();
        let (cap, r) = (capture.clone(), ring.clone());
        let started = match tokio::task::spawn_blocking(move || cap.start(r)).await {
            Ok(res) => res,
            Err(e) => Err(anyhow::anyhow!("capture thread failed: {e}")),
        };
        let _guard = match started {
            Ok(g) => {
                attempt = 0;
                first = false;
                g
            }
            Err(e) => {
                if attempt == 0 {
                    tracing::warn!("visualizer: audio capture unavailable: {e}");
                }
                if first {
                    failed.store(true, std::sync::atomic::Ordering::SeqCst);
                    return;
                }
                tokio::time::sleep(REOPEN_BACKOFF[attempt.min(REOPEN_BACKOFF.len() - 1)]).await;
                attempt += 1;
                continue;
            }
        };
        let mut tick = tokio::time::interval(FRAME_EVERY);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut last_pushed = 0;
        let mut next_device_check = tokio::time::Instant::now() + DEVICE_CHECK_EVERY;
        let reason = loop {
            tick.tick().await;
            if ring.has_error() {
                break "stream error";
            }
            if tokio::time::Instant::now() >= next_device_check {
                next_device_check += DEVICE_CHECK_EVERY;
                let cap = capture.clone();
                if tokio::task::spawn_blocking(move || cap.device_id()).await.ok().is_some_and(|now| now != device) {
                    break "default output device changed";
                }
            }
            let (rate, pushed) = ring.snapshot_into(&mut samples);
            // WASAPI loopback delivers nothing while the PC is silent: treat that as zeros.
            let raw = if pushed == last_pushed || rate == 0 { vec![0.0; BANDS] } else { analyzer.bands(&samples, rate, BANDS) };
            last_pushed = pushed;
            let f = frame(smoother.apply(&raw));
            let silent = is_silent(&f);
            if let Some((was_silent, at)) = last_sent {
                if silent && was_silent && at.elapsed() < SILENT_EVERY {
                    continue;
                }
            }
            last_sent = Some((silent, tokio::time::Instant::now()));
            let Some(inner) = inner.upgrade() else { return };
            inner.publish_frame(&f);
        };
        tracing::warn!("visualizer: {reason}; reopening audio capture");
        drop(_guard); // stop the old stream before opening the next
        tokio::time::sleep(REOPEN_BACKOFF[0]).await;
    }
}

/// Once a second: finish due countdowns (haptic + banner to every session) and refresh visible
/// timers (a running stopwatch changes every second).
async fn run_timers(inner: Weak<Inner>) {
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tick.tick().await;
        let Some(inner) = inner.upgrade() else { return };
        let now = inner.now();
        let finished = inner.timers.lock().unwrap().as_mut().map(|t| t.tick(now)).unwrap_or_default();
        if !finished.is_empty() {
            if let Some(st) = inner.app() {
                st.broadcast(ServerMsg::Haptic { pattern: "finish".into() });
                st.broadcast(ServerMsg::banner("info", "Timer done"));
            }
        }
        let shown: Vec<(String, TimerCfg)> = {
            let views = inner.views.lock().unwrap();
            let mut v: Vec<(String, TimerCfg)> =
                views.values().flatten().filter_map(|v| Some((v.tile.clone(), timer_cfg(&v.kind)?))).collect();
            v.sort_by(|a, b| a.0.cmp(&b.0));
            v.dedup_by(|a, b| a.0 == b.0);
            v
        };
        for (tile, tc) in shown {
            inner.push_timer(&tile, tc);
        }
        if !inner.timers.lock().unwrap().as_ref().is_some_and(Timers::any_running) {
            inner.reconcile(); // nothing runs any more: stop ticking
        }
    }
}

/// Real sources: SMTC now playing, Core Audio volume, system gauges and the process list.
#[cfg(windows)]
pub fn install_real(st: &AppState) {
    match now_playing::Smtc::new() {
        Ok(m) => st.widgets.add_source(Box::new(now_playing::NowPlaying::new(Arc::new(m)).with_store(st.art.clone()))),
        Err(e) => tracing::warn!("now playing unavailable: {e}"),
    }
    match volume::CoreAudio::new() {
        Ok(v) => st.widgets.install_volume(Arc::new(v)),
        Err(e) => tracing::warn!("volume unavailable: {e}"),
    }
    st.widgets.set_visualizer_capture(Arc::new(visualizer::CpalCapture));
    // One process sampler for the gauges' top lists and the Processes sheets.
    let procs = Arc::new(crate::procs::SystemProcs::new());
    st.procs.set_source(procs.clone());
    match gauges::Gauges::with_procs(procs) {
        Ok(g) => st.widgets.add_source(Box::new(g)),
        Err(e) => tracing::warn!("system gauges unavailable: {e}"),
    }
}
