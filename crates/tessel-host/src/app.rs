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

/// One WebSocket connection. Two connections from the same device are two independent sessions.
pub struct Session {
    pub id: u64,
    pub device: DeviceId,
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
    pub fn send(&self, msg: impl Into<Out>) {
        let _ = self.tx.send(msg.into());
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
    /// Exe of the most recent foreground window, so a device that connects later starts on its
    /// context profile.
    pub foreground: Mutex<Option<String>>,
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
            foreground: Mutex::new(None),
        });
        st.widgets.bind(&st);
        let weak = Arc::downgrade(&st);
        st.agents.set_listener(move |change| {
            let Some(st) = weak.upgrade() else { return };
            st.broadcast(st.agents.message());
            if change == Change::NewRequest {
                st.broadcast(ServerMsg::Haptic { pattern: "attention".into() });
            }
            st.refresh_all(); // agents_badge
        });
        Ok(st)
    }

    /// Sessions (any device) that sent a frame within the liveness window; a half-open socket
    /// from a sleeping phone does not count.
    pub fn live_session_count(&self) -> usize {
        let stale_after = self.liveness.read().unwrap().stale_after;
        self.all_sessions().iter().filter(|s| s.is_live(stale_after)).count()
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
        let cfg = self.config.load();
        let name = self.device_name(device);
        let devs = &cfg.global.devices;
        let exists = |p: &str| tessel_core::profile_for(&cfg, &name, p).is_some();
        let configured = [devs.get(&name), devs.get("default")]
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
                .or_else(|| cfg.device_profiles.get(&name).and_then(|m| m.keys().next()))
                .cloned()
                .unwrap_or_default(),
        }
    }

    /// Register a new session and the receiver for its outbound frames.
    pub fn add_session(&self, device: DeviceId) -> (Arc<Session>, mpsc::UnboundedReceiver<Out>) {
        let (tx, rx) = mpsc::unbounded_channel();
        let mut nav = NavState::new(self.start_profile(&device));
        if let Some(exe) = self.foreground.lock().unwrap().as_deref() {
            nav.follow_context(exe, &self.config.load(), &self.device_name(&device));
        }
        let s = Arc::new(Session {
            id: self.next_session.fetch_add(1, Ordering::Relaxed),
            device,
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
        Ok(removed)
    }

    fn all_sessions(&self) -> Vec<Arc<Session>> {
        self.sessions.lock().unwrap().values().cloned().collect()
    }

    /// Send to every connected session.
    pub fn broadcast(&self, msg: impl Into<Out>) {
        let out: Out = msg.into();
        for s in self.all_sessions() {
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
