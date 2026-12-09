//! Claude Code sessions and permission requests reported by `tessel-hook`.
//!
//! Status hooks update a session store. A `PermissionRequest` hook blocks in [`Agents::request`]
//! until a device answers ([`Agents::decide`]) or the timeout passes. Timed-out cards stay visible
//! ("answered in terminal") until the next status event for their session.
use crate::protocol::ServerMsg;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tokio::sync::oneshot;

/// How long the host waits for a device before answering "no decision".
pub const PERMISSION_TIMEOUT: Duration = Duration::from_secs(20);
/// A `Done` session stays listed this long.
const DONE_LINGER: Duration = Duration::from_secs(60);
const SUMMARY_MAX_CHARS: usize = 4000;
/// Tools whose Allow is a plain tap; every other tool needs a 600 ms hold.
const TAP_ALLOW_TOOLS: &[&str] =
    &["Read", "Glob", "Grep", "Edit", "Write", "MultiEdit", "NotebookEdit", "WebFetch", "WebSearch"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Decision {
    Allow,
    Deny,
    /// No decision: Claude Code shows its normal terminal prompt.
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AlreadyAnswered;

impl std::fmt::Display for AlreadyAnswered {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("already answered")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionState {
    Thinking,
    Tool(String),
    Waiting,
    Idle,
    Done,
}

/// One Claude Code session. Serialized for the client as
/// `{id, project, state: "thinking"|"tool"|"waiting"|"idle"|"done", tool?, last_tool?, started_ms}`.
#[derive(Debug, Clone, PartialEq)]
pub struct AgentSession {
    pub id: String,
    pub project: String,
    pub state: SessionState,
    pub last_tool: Option<String>,
    /// Unix ms when the host first saw the session.
    pub started_ms: u64,
}

impl Serialize for AgentSession {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct Wire<'a> {
            id: &'a str,
            project: &'a str,
            state: &'static str,
            #[serde(skip_serializing_if = "Option::is_none")]
            tool: Option<&'a str>,
            last_tool: Option<&'a str>,
            started_ms: u64,
        }
        let (state, tool) = match &self.state {
            SessionState::Thinking => ("thinking", None),
            SessionState::Tool(t) => ("tool", Some(t.as_str())),
            SessionState::Waiting => ("waiting", None),
            SessionState::Idle => ("idle", None),
            SessionState::Done => ("done", None),
        };
        Wire {
            id: &self.id,
            project: &self.project,
            state,
            tool,
            last_tool: self.last_tool.as_deref(),
            started_ms: self.started_ms,
        }
        .serialize(s)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PendingState {
    Pending,
    /// The hook gave up; Claude Code asked in the terminal. Greyed until the session's next event.
    TimedOut,
}

/// A permission card as shown on the deck.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Pending {
    pub req_id: String,
    pub session_id: String,
    pub project: String,
    pub tool: String,
    /// Bash command, file path, or compact JSON of the tool input.
    pub summary: String,
    /// The summary was cut at the limit: the user can't see the whole thing, so Allow is refused client-side.
    pub truncated: bool,
    /// Allow needs a hold (anything not in the tap-to-allow tool list).
    pub needs_hold: bool,
    pub expires_at_ms: u64,
    pub state: PendingState,
}

/// What changed, for the listener.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Updated,
    /// A new pending card: devices should get attention.
    NewRequest,
}

type Listener = Arc<dyn Fn(Change) + Send + Sync>;

#[derive(Default)]
struct Store {
    sessions: HashMap<String, AgentSession>,
    /// Bumped on every event per session so a stale `Done` removal timer does nothing.
    generation: HashMap<String, u64>,
    /// Cards in arrival order.
    pending: Vec<Pending>,
    /// Requests still waiting on an answer.
    waiters: HashMap<String, oneshot::Sender<bool>>,
}

#[derive(Default)]
struct Inner {
    store: Mutex<Store>,
    next_req: AtomicU64,
    listener: Mutex<Option<Listener>>,
}

#[derive(Clone, Default)]
pub struct Agents(Arc<Inner>);

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn str_field<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    v.get(k).and_then(Value::as_str)
}

/// Last path component of `cwd` (either separator).
fn project_of(hook: &Value) -> String {
    let cwd = str_field(hook, "cwd").unwrap_or("");
    cwd.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or("").to_string()
}

fn summary_of(tool: &str, input: &Value) -> (String, bool) {
    let field = match tool {
        "Bash" => str_field(input, "command"),
        "Edit" | "Write" | "Read" | "MultiEdit" => str_field(input, "file_path"),
        _ => None,
    };
    let s = match field {
        Some(f) => f.to_string(),
        None => serde_json::to_string(input).unwrap_or_default(),
    };
    let truncated = s.chars().nth(SUMMARY_MAX_CHARS).is_some();
    (s.chars().take(SUMMARY_MAX_CHARS).collect(), truncated)
}

impl Agents {
    pub fn new() -> Self {
        Self::default()
    }

    /// Called after every change (outside the store lock).
    pub fn set_listener(&self, f: impl Fn(Change) + Send + Sync + 'static) {
        *self.0.listener.lock().unwrap() = Some(Arc::new(f));
    }

    fn store(&self) -> MutexGuard<'_, Store> {
        self.0.store.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn changed(&self, c: Change) {
        let l = self.0.listener.lock().unwrap().clone();
        if let Some(l) = l {
            l(c);
        }
    }

    /// Sessions, oldest first.
    pub fn sessions(&self) -> Vec<AgentSession> {
        let mut v: Vec<_> = self.store().sessions.values().cloned().collect();
        v.sort_by(|a, b| a.started_ms.cmp(&b.started_ms).then_with(|| a.id.cmp(&b.id)));
        v
    }

    /// Cards (pending and timed out), oldest first.
    pub fn pending(&self) -> Vec<Pending> {
        self.store().pending.clone()
    }

    /// Cards still waiting on an answer (no timed-out ones), oldest first: what a notify-role
    /// connection shows as notifications.
    pub fn waiting(&self) -> Vec<Pending> {
        self.store().pending.iter().filter(|p| p.state == PendingState::Pending).cloned().collect()
    }

    /// Whether Allow on this waiting card needs the deck's explicit confirm (a hold, or the
    /// summary was cut). `None` if the card is not waiting.
    pub fn needs_confirm(&self, req_id: &str) -> Option<bool> {
        self.store()
            .pending
            .iter()
            .find(|p| p.req_id == req_id && p.state == PendingState::Pending)
            .map(|p| p.needs_hold || p.truncated)
    }

    /// Number of cards still waiting on an answer.
    pub fn badge(&self) -> u32 {
        self.store().pending.iter().filter(|p| p.state == PendingState::Pending).count() as u32
    }

    pub fn message(&self) -> ServerMsg {
        ServerMsg::Agents { sessions: self.sessions(), pending: self.pending() }
    }

    /// Insert or update the session a hook belongs to; returns its new generation.
    fn touch(store: &mut Store, hook: &Value, state: Option<SessionState>) -> Option<(String, u64)> {
        let id = str_field(hook, "session_id").filter(|s| !s.is_empty())?.to_string();
        let project = project_of(hook);
        let s = store.sessions.entry(id.clone()).or_insert_with(|| AgentSession {
            id: id.clone(),
            project: project.clone(),
            state: SessionState::Idle,
            last_tool: None,
            started_ms: now_ms(),
        });
        if !project.is_empty() {
            s.project = project;
        }
        if let Some(st) = state {
            if let SessionState::Tool(t) = &st {
                s.last_tool = Some(t.clone());
            }
            s.state = st;
        }
        let g = store.generation.entry(id.clone()).or_default();
        *g += 1;
        Some((id, *g))
    }

    /// A status hook (`SessionStart`, `PreToolUse`, ...). Any event for a session also clears its
    /// timed-out cards (the prompt was answered in the terminal). Pending cards are left alone:
    /// subagents and parallel tools send events for the same session while a hook still waits.
    pub fn status(&self, hook: &Value) {
        let tool = || str_field(hook, "tool_name").unwrap_or("?").to_string();
        let state = match str_field(hook, "hook_event_name").unwrap_or("") {
            "SessionStart" | "Stop" => Some(SessionState::Idle),
            "UserPromptSubmit" | "PostToolUse" | "PostToolUseFailure" => Some(SessionState::Thinking),
            "PreToolUse" => Some(SessionState::Tool(tool())),
            "Notification" => Some(SessionState::Waiting),
            "SessionEnd" => Some(SessionState::Done),
            _ => None,
        };
        let done = state == Some(SessionState::Done);
        let touched = {
            let mut st = self.store();
            let touched = Self::touch(&mut st, hook, state);
            if let Some((id, _)) = &touched {
                st.pending.retain(|p| !(&p.session_id == id && p.state == PendingState::TimedOut));
            }
            touched
        };
        let Some((id, generation)) = touched else { return };
        if done {
            let me = self.clone();
            tokio::spawn(async move {
                tokio::time::sleep(DONE_LINGER).await;
                let removed = {
                    let mut st = me.store();
                    let current = st.generation.get(&id) == Some(&generation)
                        && st.sessions.get(&id).is_some_and(|s| s.state == SessionState::Done);
                    if current {
                        st.sessions.remove(&id);
                        st.generation.remove(&id);
                        let Store { pending, waiters, .. } = &mut *st;
                        pending.retain(|p| p.session_id != id || waiters.contains_key(&p.req_id));
                    }
                    current
                };
                if removed {
                    me.changed(Change::Updated);
                }
            });
        }
        self.changed(Change::Updated);
    }

    /// A `PermissionRequest` hook. Blocks until a device answers or `timeout` passes. With no
    /// device connected, answers `None` at once without showing a card.
    pub async fn request(&self, hook: Value, timeout: Duration, devices_connected: usize) -> Decision {
        if devices_connected == 0 {
            return Decision::None;
        }
        let req_id = format!("r{}", self.0.next_req.fetch_add(1, Ordering::Relaxed) + 1);
        let tool = str_field(&hook, "tool_name").unwrap_or("?").to_string();
        let input = hook.get("tool_input").cloned().unwrap_or(Value::Null);
        let (summary, truncated) = summary_of(&tool, &input);
        let card = Pending {
            req_id: req_id.clone(),
            session_id: str_field(&hook, "session_id").unwrap_or("").to_string(),
            project: project_of(&hook),
            summary,
            truncated,
            needs_hold: !TAP_ALLOW_TOOLS.contains(&tool.as_str()),
            tool,
            expires_at_ms: now_ms() + timeout.as_millis() as u64,
            state: PendingState::Pending,
        };
        let (tx, rx) = oneshot::channel();
        {
            let mut st = self.store();
            Self::touch(&mut st, &hook, Some(SessionState::Waiting));
            st.pending.push(card);
            st.waiters.insert(req_id.clone(), tx);
        }
        // If the hook disconnects (future dropped) or times out, the card turns "timed out".
        let guard = TimeoutOnDrop { agents: self.clone(), req_id };
        self.changed(Change::NewRequest);
        let decision = match tokio::time::timeout(timeout, rx).await {
            Ok(Ok(true)) => Decision::Allow,
            Ok(Ok(false)) => Decision::Deny,
            Ok(Err(_)) | Err(_) => Decision::None,
        };
        drop(guard);
        decision
    }

    /// A device's answer. The first answer wins; later ones (or answers after the timeout) get
    /// `AlreadyAnswered`.
    pub fn decide(&self, req_id: &str, allow: bool, device: &str) -> Result<(), AlreadyAnswered> {
        let tx = {
            let mut st = self.store();
            let tx = st.waiters.remove(req_id).ok_or(AlreadyAnswered)?;
            st.pending.retain(|p| p.req_id != req_id);
            tx
        };
        tracing::info!("device {device} answered {req_id}: {}", if allow { "allow" } else { "deny" });
        let _ = tx.send(allow);
        self.changed(Change::Updated);
        Ok(())
    }

    /// No device can answer any more (the last one left): every waiting hook gets "none" now and
    /// its card turns "timed out".
    pub fn abandon_all(&self) {
        let ids: Vec<String> = self.store().waiters.keys().cloned().collect();
        for id in ids {
            self.time_out(&id);
        }
    }

    fn time_out(&self, req_id: &str) {
        let changed = {
            let mut st = self.store();
            if st.waiters.remove(req_id).is_some() {
                if let Some(p) = st.pending.iter_mut().find(|p| p.req_id == req_id) {
                    p.state = PendingState::TimedOut;
                }
                true
            } else {
                false
            }
        };
        if changed {
            self.changed(Change::Updated);
        }
    }
}

struct TimeoutOnDrop {
    agents: Agents,
    req_id: String,
}

impl Drop for TimeoutOnDrop {
    fn drop(&mut self) {
        self.agents.time_out(&self.req_id);
    }
}
