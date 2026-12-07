//! Glue between WS presses and [`run_action`]: runs each action on its own task, reports errors
//! to the device as banners, and aborts a session's in-flight actions when it disconnects.
use super::{run_action, Backend, NavSink};
use crate::app::{AppState, ClientHandler, Session};
use crate::protocol::ServerMsg;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, Weak};
use tessel_core::config::Action;
use tessel_core::NavCmd;
use tokio::task::AbortHandle;

/// Navigates one session directly. The session's nav state and dirty flag are thread-safe, so a
/// `multi` step like `{ folder = "apps" }` takes effect on the pressing device immediately, with
/// no round trip through the session loop.
struct SessionNav {
    st: Arc<AppState>,
    sess: Arc<Session>,
}

impl NavSink for SessionNav {
    fn nav(&mut self, cmd: NavCmd) -> Result<(), String> {
        let cfg = self.st.config.load();
        let res = self.sess.nav.lock().unwrap().apply(cmd, &cfg);
        if res.is_ok() {
            self.sess.mark_dirty();
        }
        res
    }
}

pub struct ActionRunner {
    state: Weak<AppState>,
    backend: Arc<dyn Backend>,
    /// Actions run one at a time across the host so two devices can't interleave keystrokes.
    gate: Arc<tokio::sync::Mutex<()>>,
    /// In-flight action tasks by session id, then task id.
    tasks: Arc<Mutex<HashMap<u64, HashMap<u64, AbortHandle>>>>,
    next_task: std::sync::atomic::AtomicU64,
}

impl ActionRunner {
    pub fn new(state: &Arc<AppState>, backend: Arc<dyn Backend>) -> Arc<Self> {
        Arc::new(Self {
            state: Arc::downgrade(state),
            backend,
            gate: Arc::default(),
            tasks: Arc::default(),
            next_task: 1.into(),
        })
    }

    /// Install a runner on `state` as its client handler.
    pub fn install(state: &Arc<AppState>, backend: Arc<dyn Backend>) {
        state.set_handler(Self::new(state, backend));
    }

    /// Number of in-flight actions for a session (for tests).
    pub fn in_flight(&self, session: u64) -> usize {
        self.tasks.lock().unwrap().get(&session).map_or(0, |m| m.len())
    }
}

impl ClientHandler for ActionRunner {
    fn action(&self, session: &Session, tile: &str, action: Action) {
        let Some(st) = self.state.upgrade() else { return };
        let Some(sess) = st.sessions.lock().unwrap().get(&session.id).cloned() else { return };
        let (backend, gate, tasks) = (self.backend.clone(), self.gate.clone(), self.tasks.clone());
        let task_id = self.next_task.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let tile = tile.to_string();
        // Hold the map lock across spawn+insert so the task's own cleanup can't run before its
        // handle is registered.
        let mut map = self.tasks.lock().unwrap();
        let h = tokio::spawn(async move {
            let _turn = gate.lock().await;
            let mut nav = SessionNav { st: st.clone(), sess: sess.clone() };
            if let Err(e) = run_action(&*backend, &action, &mut nav).await {
                tracing::warn!("action on {tile} failed: {e}");
                st.send_to(&sess.device, ServerMsg::banner("error", e.to_string()));
            }
            if let Some(m) = tasks.lock().unwrap().get_mut(&sess.id) {
                m.remove(&task_id);
            }
        });
        map.entry(session.id).or_default().insert(task_id, h.abort_handle());
    }

    fn session_ended(&self, session: &Session) {
        if let Some(m) = self.tasks.lock().unwrap().remove(&session.id) {
            for h in m.into_values() {
                h.abort(); // dropping the future drops its KeyGuard, releasing held keys
            }
        }
    }
}
