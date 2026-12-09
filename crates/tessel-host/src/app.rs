use crate::agents::{Agents, Change};
use crate::devices::{DeviceId, Devices};
use crate::pairing::Pairing;
use crate::protocol::{Out, ServerMsg};
use arc_swap::ArcSwap;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};
use tessel_core::{Banner, Config, NavState};
use tokio::sync::{mpsc, Notify};

/// Device id the PC editor's sessions use (its edit history and undo).
pub const PC_EDITOR: &str = "pc-editor";

/// One WebSocket connection. Two connections from the same device are two independent sessions.
pub struct Session {
    pub id: u64,
    pub device: DeviceId,
    /// The PC settings window (loopback `/ws-local`): edits as [`PC_EDITOR`], never runs tile
    /// actions, is not a device that can answer permission cards.
    pub pc_editor: bool,
    /// A notify-role connection (`/ws?role=notify`, the Android app's background service): gets
    /// only [`ServerMsg::Permissions`], may only answer permission requests. Counts as a live
    /// device for permission requests.
    pub notify: bool,
    /// Notify role: the device can show request notifications right now (notification permission
    /// granted, requests channel not blocked). Only then does it count as a live device; reported
    /// on connect and on every change.
    pub can_show: std::sync::atomic::AtomicBool,
    /// PC editor: the paired device whose view it shows and edits; `None` = the shared view (no
    /// device layer). Always `None` for a device's own session.
    pub view_as: Mutex<Option<String>>,
    pub nav: Mutex<NavState>,
    /// Tile ids of widgets currently on screen (from the client's `Visible` message).
    pub visible: Mutex<Vec<String>>,
    /// When the last frame of any kind (including Pong) arrived from the client.
    last_seen: Mutex<Instant>,
    tx: mpsc::UnboundedSender<Out>,
    dirty: Notify,
    /// Newest binary frame not yet written to the socket. A new frame replaces it, so a slow
    /// client never has more than one pending.
    frame: Mutex<Option<Vec<u8>>>,
    frame_ready: Notify,
    /// Set when the device was unpaired: the session loop ends and closes the socket.
    kick: Notify,
}

impl Session {
    /// Queue a frame. Dropped for a notify-role session: it gets only [`Session::send_notify`].
    pub fn send(&self, msg: impl Into<Out>) {
        if !self.notify {
            let _ = self.tx.send(msg.into());
        }
    }

    /// Queue a frame for a notify-role session (no-op for any other session).
    pub fn send_notify(&self, msg: impl Into<Out>) {
        if self.notify {
            let _ = self.tx.send(msg.into());
        }
    }

    /// Queue a binary frame, replacing any frame the writer has not taken yet.
    pub fn send_frame(&self, frame: Vec<u8>) {
        *self.frame.lock().unwrap() = Some(frame);
        self.frame_ready.notify_one();
    }

    /// The pending binary frame, if any (the session writer's side of [`Session::send_frame`]).
    pub fn take_frame(&self) -> Option<Vec<u8>> {
        self.frame.lock().unwrap().take()
    }

    pub(crate) async fn frame_ready(&self) {
        self.frame_ready.notified().await;
    }

    /// Record that the client sent something.
    pub fn seen(&self) {
        *self.last_seen.lock().unwrap() = Instant::now();
    }

    /// Whether the client sent anything within `stale_after`.
    pub fn is_live(&self, stale_after: Duration) -> bool {
        self.last_seen.lock().unwrap().elapsed() <= stale_after
    }

    /// End this session's WebSocket (the device was unpaired).
    pub fn close(&self) {
        self.kick.notify_one(); // keeps a permit if the loop is not waiting right now
    }

    pub(crate) async fn closed(&self) {
        self.kick.notified().await;
    }

    /// Ask the session loop to rebuild and (if changed) push a snapshot.
    pub fn mark_dirty(&self) {
        self.dirty.notify_one();
    }

    pub(crate) async fn dirty(&self) {
        self.dirty.notified().await;
    }
}

/// Runs tile actions that are not navigation. The real implementation is installed via
/// [`AppState::set_handler`]; the default only logs. Widget messages (`Visible`, `Slider`,
/// widget presses) go to [`AppState::widgets`] instead.
pub trait ClientHandler: Send + Sync {
    /// A press whose action is not navigation (hotkey, launch, media, ...).
    fn action(&self, session: &Session, tile: &str, action: tessel_core::config::Action) {
        tracing::info!("device {} pressed {tile}: {action:?} (no action handler yet)", session.device.0);
    }
    /// The session's WebSocket ended; drop any work still running on its behalf.
    fn session_ended(&self, _session: &Session) {}
}

/// WebSocket heartbeat: the host pings every `ping_every`; a session that sent nothing for
/// `stale_after` is not counted as a device and is closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Liveness {
    pub ping_every: Duration,
    pub stale_after: Duration,
}

impl Liveness {
    /// Notify-role sessions (a background service on a sleeping tablet): pinged 3x less often
    /// (fewer radio wakeups) and given 3x longer before they count as gone (Wi-Fi power save can
    /// hold packets for seconds).
    pub fn for_notify(self) -> Self {
        Self { ping_every: self.ping_every * 3, stale_after: self.stale_after * 3 }
    }
}

impl Default for Liveness {
    fn default() -> Self {
        Self { ping_every: Duration::from_secs(5), stale_after: Duration::from_secs(15) }
    }
}

/// The live config together with its revision. Stored as one value in [`AppState::config`], so
/// every reader sees a matching pair: a snapshot can never carry a `rev` for a config other than
/// the one it was built from. Derefs to [`Config`].
#[derive(Debug)]
pub struct RevConfig {
    pub config: Config,
    /// Bumped every time a new config is swapped in (see [`AppState::store_config`]).
    pub rev: u64,
}

impl std::ops::Deref for RevConfig {
    type Target = Config;
    fn deref(&self) -> &Config {
        &self.config
    }
}

struct LogOnly;
impl ClientHandler for LogOnly {}

pub struct AppState {
    /// Live config and its revision, swapped atomically as one unit.
    pub config: ArcSwap<RevConfig>,
    pub config_dir: PathBuf,
    pub devices: Devices,
    pub pairing: Pairing,
    /// Live sessions by session id.
    pub sessions: Mutex<HashMap<u64, Arc<Session>>>,
    /// Client served from disk instead of the embedded copy (`TESSEL_CLIENT_DIR`).
    pub client_dir: Option<PathBuf>,
    /// Current config error, shown as a banner in every snapshot until a load succeeds.
    pub last_error: Mutex<Option<Banner>>,
    /// Claude Code sessions and permission requests.
    pub agents: Agents,
    /// Heartbeat timing, read when a session starts (tests shorten it).
    pub liveness: RwLock<Liveness>,
    /// Live widget data (now playing, volume, gauges, timers).
    pub widgets: crate::widgets::Manager,
    /// Processes sheets streaming to sessions.
    pub procs: crate::procs::Streams,
    /// Lyrics for the current track, fetched from LRCLIB for sessions on the lyrics screen.
    pub lyrics: crate::lyrics::Lyrics,
    /// Omarchy theme imports (one at a time) and the fetcher they use.
    pub omarchy: crate::omarchy::Importer,
    /// The current album art as a JPEG, served at `/art/<hash>`.
    pub art: crate::widgets::now_playing::ArtStore,
    /// Exe of the most recent foreground window, so a device that connects later starts on its
    /// context profile.
    pub foreground: Mutex<Option<String>>,
    /// The TLS listener's key fingerprint, instance id and port, once it is up (M2c). Sent in the
    /// pair QR and pair response; absent = no TLS (the app stays on plain HTTP).
    pub secure: std::sync::OnceLock<crate::tls::Secure>,
    next_session: AtomicU64,
    handler: RwLock<Arc<dyn ClientHandler>>,
}

impl AppState {
    pub fn new(config_dir: PathBuf, config: Config, client_dir: Option<PathBuf>) -> anyhow::Result<Arc<Self>> {
        let devices = Devices::load(&config_dir)?;
        let st = Arc::new(Self {
            config: ArcSwap::from_pointee(RevConfig { config, rev: 1 }),
            config_dir,
            devices,
            pairing: Pairing::new(),
            sessions: Mutex::new(HashMap::new()),
            client_dir,
            last_error: Mutex::new(None),
            next_session: AtomicU64::new(1),
            handler: RwLock::new(Arc::new(LogOnly)),
            agents: Agents::new(),
            liveness: RwLock::new(Liveness::default()),
            widgets: crate::widgets::Manager::new(),
            procs: crate::procs::Streams::default(),
            lyrics: crate::lyrics::Lyrics::default(),
            omarchy: Default::default(),
            art: Default::default(),
            foreground: Mutex::new(None),
            secure: std::sync::OnceLock::new(),
        });
        st.widgets.bind(&st);
        let weak = Arc::downgrade(&st);
        st.agents.set_listener(move |change| {
            let Some(st) = weak.upgrade() else { return };
            st.send_to_devices(st.agents.message());
            let perms = Out::from(ServerMsg::Permissions { pending: st.agents.waiting() });
            for s in st.all_sessions().iter().filter(|s| s.notify) {
                s.send_notify(perms.clone());
            }
            if change == Change::NewRequest {
                st.send_to_devices(ServerMsg::Haptic { pattern: "attention".into() });
            }
            st.refresh_all(); // agents_badge
        });
        Ok(st)
    }

    /// Device sessions (deck, or notify role that can show requests) that sent a frame within the
    /// liveness window; a
    /// half-open socket from a sleeping phone does not count, and neither does the PC editor (it
    /// shows no permission cards).
    pub fn live_session_count(&self) -> usize {
        let live = *self.liveness.read().unwrap();
        let notify_stale = live.for_notify().stale_after;
        self.all_sessions()
            .iter()
            .filter(|s| !s.pc_editor && (!s.notify || s.can_show.load(Ordering::Relaxed)))
            .filter(|s| s.is_live(if s.notify { notify_stale } else { live.stale_after }))
            .count()
    }

    pub fn set_handler(&self, h: Arc<dyn ClientHandler>) {
        *self.handler.write().unwrap() = h;
    }

    pub fn handler(&self) -> Arc<dyn ClientHandler> {
        self.handler.read().unwrap().clone()
    }

    /// The device's name (the key of its `[devices."<name>"]` table and `devices/<name>/`
    /// folder); empty if it is not registered.
    pub fn device_name(&self, device: &DeviceId) -> String {
        self.devices.name_of(device).unwrap_or_default()
    }

    /// The device name a session builds its view for and edits as: its own device's, or for the
    /// PC editor the device it views as (`""` = shared).
    pub fn session_device_name(&self, sess: &Session) -> String {
        if sess.pc_editor {
            sess.view_as.lock().unwrap().clone().unwrap_or_default()
        } else {
            self.device_name(&sess.device)
        }
    }

    /// Current config revision. To pair it with a config, read both from one
    /// `self.config.load()` instead.
    pub fn rev(&self) -> u64 {
        self.config.load().rev
    }

    /// Swap in `config` with the next revision, as one atomic store. Returns the new revision.
    pub fn store_config(&self, config: Config) -> u64 {
        let prev = self.config.rcu(|cur| RevConfig { config: config.clone(), rev: cur.rev + 1 });
        prev.rev + 1
    }

    /// Profile a new session of `device` starts on: the `start_profile` of its
    /// `[devices."<name>"]` entry, else of `[devices.default]`, else `home`, else the first
    /// profile. Device-only pages count for that device.
    pub fn start_profile(&self, device: &DeviceId) -> String {
        self.start_profile_for(&self.device_name(device))
    }

    /// [`AppState::start_profile`] for a device name (`""` = the shared view).
    pub fn start_profile_for(&self, name: &str) -> String {
        let cfg = self.config.load();
        let devs = &cfg.global.devices;
        let exists = |p: &str| tessel_core::profile_for(&cfg, name, p).is_some();
        let configured = [devs.get(name), devs.get("default")]
            .into_iter()
            .flatten()
            .find_map(|d| d.start_profile.as_deref().filter(|p| !p.is_empty()))
            .filter(|p| exists(p));
        match configured {
            Some(p) => p.to_string(),
            None if exists("home") => "home".into(),
            None => cfg
                .profiles
                .keys()
                .next()
                .or_else(|| cfg.device_profiles.get(name).and_then(|m| m.keys().next()))
                .cloned()
                .unwrap_or_default(),
        }
    }

    /// Register a new session and the receiver for its outbound frames.
    pub fn add_session(&self, device: DeviceId) -> (Arc<Session>, mpsc::UnboundedReceiver<Out>) {
        let mut nav = NavState::new(self.start_profile(&device));
        if let Some(exe) = self.foreground.lock().unwrap().as_deref() {
            nav.follow_context(exe, &self.config.load(), &self.device_name(&device));
        }
        self.insert_session(device, false, false, nav)
    }

    /// Register a notify-role session of `device` (permission requests only).
    pub fn add_notify_session(&self, device: DeviceId, can_show: bool) -> (Arc<Session>, mpsc::UnboundedReceiver<Out>) {
        let nav = NavState::new(self.start_profile(&device));
        let (s, rx) = self.insert_session(device, false, true, nav);
        s.can_show.store(can_show, Ordering::Relaxed);
        (s, rx)
    }

    /// A notify session reports whether it can show requests. When it no longer can and no other
    /// device is live, waiting hooks get "no decision" at once (terminal prompt).
    pub fn set_notify_can_show(&self, sess: &Session, can_show: bool) {
        if !sess.notify || sess.can_show.swap(can_show, Ordering::Relaxed) == can_show {
            return;
        }
        tracing::info!("device {} notify: can_show = {can_show} (session {})", sess.device.0, sess.id);
        if !can_show && self.live_session_count() == 0 {
            self.agents.abandon_all();
        }
    }

    /// Register a PC editor session: starts on the shared view, and does not follow the
    /// foreground app (that is the browser it runs in).
    pub fn add_pc_editor_session(&self) -> (Arc<Session>, mpsc::UnboundedReceiver<Out>) {
        let nav = NavState::new(self.start_profile_for(""));
        self.insert_session(DeviceId(PC_EDITOR.into()), true, false, nav)
    }

    fn insert_session(&self, device: DeviceId, pc_editor: bool, notify: bool, nav: NavState) -> (Arc<Session>, mpsc::UnboundedReceiver<Out>) {
        let (tx, rx) = mpsc::unbounded_channel();
        let s = Arc::new(Session {
            id: self.next_session.fetch_add(1, Ordering::Relaxed),
            device,
            pc_editor,
            notify,
            can_show: std::sync::atomic::AtomicBool::new(false),
            view_as: Mutex::new(None),
            nav: Mutex::new(nav),
            visible: Mutex::new(vec![]),
            last_seen: Mutex::new(Instant::now()),
            tx,
            dirty: Notify::new(),
            frame: Mutex::new(None),
            frame_ready: Notify::new(),
            kick: Notify::new(),
        });
        self.sessions.lock().unwrap().insert(s.id, s.clone());
        (s, rx)
    }

    pub fn remove_session(&self, id: u64) {
        self.sessions.lock().unwrap().remove(&id);
        if self.live_session_count() == 0 {
            self.agents.abandon_all();
        }
    }

    /// Revoke a device and close all its live sessions. `false` if it was not registered.
    pub fn unpair(&self, device: &DeviceId) -> anyhow::Result<bool> {
        let removed = self.devices.remove(device)?;
        for s in self.all_sessions().iter().filter(|s| &s.device == device) {
            s.close();
        }
        // PC editors viewing a name no paired device has any more go back to the shared view (its
        // config stays, keyed by name, and shows again if a device pairs under that name).
        let names = self.devices.names();
        for s in self.all_sessions().iter().filter(|s| s.pc_editor) {
            let mut view = s.view_as.lock().unwrap();
            if view.as_ref().is_some_and(|n| !names.contains(n)) {
                *view = None;
                *s.nav.lock().unwrap() = NavState::new(self.start_profile_for(""));
            }
        }
        self.refresh_pc_editors();
        Ok(removed)
    }

    pub(crate) fn all_sessions(&self) -> Vec<Arc<Session>> {
        self.sessions.lock().unwrap().values().cloned().collect()
    }

    /// Send to every connected session.
    pub fn broadcast(&self, msg: impl Into<Out>) {
        let out: Out = msg.into();
        for s in self.all_sessions() {
            s.send(out.clone());
        }
    }

    /// Send to every device session (not the PC editor).
    pub fn send_to_devices(&self, msg: impl Into<Out>) {
        let out: Out = msg.into();
        for s in self.all_sessions().iter().filter(|s| !s.pc_editor) {
            s.send(out.clone());
        }
    }

    /// Send to every session of one device.
    pub fn send_to(&self, device: &DeviceId, msg: impl Into<Out>) {
        let out: Out = msg.into();
        for s in self.all_sessions().iter().filter(|s| &s.device == device) {
            s.send(out.clone());
        }
    }

    /// Sessions whose client reports `tile` as visible.
    pub fn sessions_showing(&self, tile: &str) -> Vec<Arc<Session>> {
        self.all_sessions()
            .into_iter()
            .filter(|s| s.visible.lock().unwrap().iter().any(|w| w == tile))
            .collect()
    }

    /// PC editor sessions rebuild their snapshot (the device list or a viewport changed).
    pub fn refresh_pc_editors(&self) {
        for s in self.all_sessions().iter().filter(|s| s.pc_editor) {
            s.mark_dirty();
        }
    }

    /// Every session rebuilds its snapshot (after a config change).
    pub fn refresh_all(&self) {
        for s in self.all_sessions() {
            s.mark_dirty();
        }
    }

    /// Set or clear the config-error banner and refresh every session.
    pub fn set_config_error(&self, e: Option<Banner>) {
        *self.last_error.lock().unwrap() = e;
        self.refresh_all();
    }

    /// Host is quitting: abort every session's in-flight actions (their key guards release any
    /// held keys) and give every waiting permission hook "no decision" so Claude Code falls back
    /// to its terminal prompt.
    pub fn shutdown(&self) {
        let handler = self.handler();
        for s in self.all_sessions() {
            handler.session_ended(&s);
        }
        self.agents.abandon_all();
    }

    pub fn banner_all(&self, level: &str, text: impl Into<String>) {
        self.broadcast(ServerMsg::banner(level, text));
    }
}
