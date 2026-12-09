//! WebSocket wire protocol. JSON text frames carry `{"t": "<type>", ...}`; binary frames are
//! reserved for the visualizer (Task 10).
use serde::{Deserialize, Serialize};
use crate::agents::{AgentSession, Pending};
use tessel_core::Snapshot;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PressKind {
    Tap,
    Long,
    Double,
    Hold,
}

/// Navigation command as sent by the client: `"back"`, `"toggle_lock"`, `{"folder":"apps"}`,
/// `{"profile":"media"}`, `{"open_screen":"agents"}`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NavMsg {
    Folder(String),
    Back,
    Profile(String),
    OpenScreen(String),
    ToggleLock,
    /// Home button: this device's start profile, top level, deck screen.
    Home,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum ClientMsg {
    Press { tile: String, kind: PressKind },
    Nav { cmd: NavMsg },
    /// Widget tile ids on screen; may include `widgets::NOW_PLAYING_FEED` (album-art looks).
    Visible { widgets: Vec<String> },
    AgentDecision { req_id: String, allow: bool },
    Slider { tile: String, value: f32 },
    /// Editor op, made against config revision `rev` (from the snapshot).
    Edit { rev: u64, op: crate::edit::EditOp },
    /// Undo this device's latest edit.
    Undo,
    /// The Processes sheet opened (or re-sorted: `open` again with the new `sort`) or closed.
    Processes {
        open: bool,
        #[serde(default)]
        sort: crate::procs::Sort,
    },
    /// End task on the process the sheet showed as `name` at `pid`. Refused for protected
    /// processes, and when the PID now belongs to another process; answered with a banner and
    /// a `KillResult`.
    Kill { pid: u32, name: String },
    /// PC editor only: build the view and edit as this paired device (`None` = shared, no device
    /// layer). Ignored from a device.
    AsDevice { name: Option<String> },
    /// A device's screen size (CSS px) and pixel ratio, on connect and resize. Kept per device
    /// name for the PC editor's preview. Ignored from the PC editor.
    Viewport { w: u32, h: u32, dpr: f32 },
    /// The lyrics screen opened (`on`) or closed. While on, the session gets a `lyrics` message on
    /// subscribe and on every track change.
    LyricsSub { on: bool },
    /// Notify role only: whether the device can show request notifications now (permission and
    /// channel). Ignored from other sessions.
    NotifyState { can_show: bool },
    /// Notify role only: liveness probe from a sleeping tablet's watchdog; answered with `pong`.
    Ping,
    /// Import the Omarchy theme at `url` (a GitHub / GitLab repository); answered with
    /// `theme_status` messages.
    ThemeImport { url: String },
    /// Delete imported theme `name` (`imported-<slug>`); answered with `theme_status`.
    ThemeDelete { name: String },
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum ServerMsg {
    Snapshot(Box<Snapshot>),
    Widget { tile: String, data: serde_json::Value },
    /// Claude Code sessions and permission cards (pending and timed out).
    Agents { sessions: Vec<AgentSession>, pending: Vec<Pending> },
    /// Notify-role connections only: the cards still waiting on an answer. Sent on connect and on
    /// every change; a request missing from the list was answered or expired.
    Permissions { pending: Vec<Pending> },
    /// Notify role only: answer to `ping`.
    Pong,
    Banner { level: String, text: String },
    Haptic { pattern: String },
    /// Reply to `edit` / `undo`. `rev` (on success): the config revision after it, usable for
    /// the next edit before the new snapshot arrives (clients keep the max of this and the
    /// snapshot's `rev`). `can_undo`: this device has an edit it could undo.
    EditResult {
        ok: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        msg: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        rev: Option<u64>,
        can_undo: bool,
    },
    /// Top processes for an open Processes sheet, every second while it is open.
    Processes { rows: Vec<crate::procs::ProcRow> },
    /// Outcome of a `kill` (the banner says why): the sheet stops showing "Ending…" on a refusal.
    KillResult { pid: u32, ok: bool },
    /// Lyrics for the current track (raw LRCLIB text; the client parses the LRC). `track_key` is
    /// `"{artist}\u{1f}{title}\u{1f}{dur_s}"`.
    Lyrics {
        track_key: String,
        synced: Option<String>,
        plain: Option<String>,
        status: crate::lyrics::Status,
    },
    /// Progress of this session's `theme_import` / `theme_delete`: `working` (with the step),
    /// then `done` (with the new preset `name`), `deleted` or `error`.
    ThemeStatus {
        state: ThemeState,
        text: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        name: Option<String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeState {
    Working,
    Done,
    Deleted,
    Error,
}

impl ServerMsg {
    pub fn banner(level: &str, text: impl Into<String>) -> Self {
        ServerMsg::Banner { level: level.into(), text: text.into() }
    }
}

/// One outbound WebSocket frame.
#[derive(Debug, Clone)]
pub enum Out {
    Text(String),
    Binary(Vec<u8>),
}

impl From<ServerMsg> for Out {
    fn from(m: ServerMsg) -> Self {
        Out::Text(serde_json::to_string(&m).expect("ServerMsg serializes"))
    }
}
impl From<&ServerMsg> for Out {
    fn from(m: &ServerMsg) -> Self {
        Out::Text(serde_json::to_string(m).expect("ServerMsg serializes"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_msgs_parse() {
        let m: ClientMsg = serde_json::from_str(r#"{"t":"press","tile":"home/0,0","kind":"hold"}"#).unwrap();
        assert_eq!(m, ClientMsg::Press { tile: "home/0,0".into(), kind: PressKind::Hold });
        let m: ClientMsg = serde_json::from_str(r#"{"t":"nav","cmd":"home"}"#).unwrap();
        assert_eq!(m, ClientMsg::Nav { cmd: NavMsg::Home });
        let m: ClientMsg = serde_json::from_str(r#"{"t":"nav","cmd":{"folder":"apps"}}"#).unwrap();
        assert_eq!(m, ClientMsg::Nav { cmd: NavMsg::Folder("apps".into()) });
        let m: ClientMsg = serde_json::from_str(r#"{"t":"nav","cmd":"back"}"#).unwrap();
        assert_eq!(m, ClientMsg::Nav { cmd: NavMsg::Back });
        let m: ClientMsg = serde_json::from_str(r#"{"t":"agent_decision","req_id":"r1","allow":true}"#).unwrap();
        assert_eq!(m, ClientMsg::AgentDecision { req_id: "r1".into(), allow: true });
        let m: ClientMsg = serde_json::from_str(r#"{"t":"slider","tile":"a","value":0.5}"#).unwrap();
        assert_eq!(m, ClientMsg::Slider { tile: "a".into(), value: 0.5 });
        let m: ClientMsg = serde_json::from_str(r#"{"t":"visible","widgets":["a"]}"#).unwrap();
        assert_eq!(m, ClientMsg::Visible { widgets: vec!["a".into()] });
        let m: ClientMsg = serde_json::from_str(r#"{"t":"undo"}"#).unwrap();
        assert_eq!(m, ClientMsg::Undo);
        let m: ClientMsg = serde_json::from_str(r#"{"t":"processes","open":true,"sort":"gpu"}"#).unwrap();
        assert_eq!(m, ClientMsg::Processes { open: true, sort: crate::procs::Sort::Gpu });
        let m: ClientMsg = serde_json::from_str(r#"{"t":"processes","open":false}"#).unwrap();
        assert_eq!(m, ClientMsg::Processes { open: false, sort: crate::procs::Sort::Cpu });
        let m: ClientMsg = serde_json::from_str(r#"{"t":"kill","pid":1234,"name":"chrome.exe"}"#).unwrap();
        assert_eq!(m, ClientMsg::Kill { pid: 1234, name: "chrome.exe".into() });
        assert!(serde_json::from_str::<ClientMsg>(r#"{"t":"kill","pid":1234}"#).is_err(), "the name is required");
        let m: ClientMsg = serde_json::from_str(r#"{"t":"as_device","name":"Tab A8"}"#).unwrap();
        assert_eq!(m, ClientMsg::AsDevice { name: Some("Tab A8".into()) });
        let m: ClientMsg = serde_json::from_str(r#"{"t":"as_device","name":null}"#).unwrap();
        assert_eq!(m, ClientMsg::AsDevice { name: None });
        let m: ClientMsg = serde_json::from_str(r#"{"t":"viewport","w":1340,"h":800,"dpr":1.5}"#).unwrap();
        assert_eq!(m, ClientMsg::Viewport { w: 1340, h: 800, dpr: 1.5 });
        let m: ClientMsg = serde_json::from_str(r#"{"t":"lyrics_sub","on":true}"#).unwrap();
        assert_eq!(m, ClientMsg::LyricsSub { on: true });
        let m: ClientMsg = serde_json::from_str(r#"{"t":"theme_import","url":"owner/repo"}"#).unwrap();
        assert_eq!(m, ClientMsg::ThemeImport { url: "owner/repo".into() });
        let m: ClientMsg = serde_json::from_str(r#"{"t":"theme_delete","name":"imported-x"}"#).unwrap();
        assert_eq!(m, ClientMsg::ThemeDelete { name: "imported-x".into() });
        let v = serde_json::to_value(ServerMsg::ThemeStatus { state: ThemeState::Done, text: "ok".into(), name: Some("imported-x".into()) }).unwrap();
        assert_eq!(v, serde_json::json!({"t":"theme_status","state":"done","text":"ok","name":"imported-x"}));
        let v = serde_json::to_value(ServerMsg::ThemeStatus { state: ThemeState::Working, text: "…".into(), name: None }).unwrap();
        assert_eq!(v, serde_json::json!({"t":"theme_status","state":"working","text":"…"}));
        let m: ClientMsg = serde_json::from_str(r#"{"t":"notify_state","can_show":false}"#).unwrap();
        assert_eq!(m, ClientMsg::NotifyState { can_show: false });
        let m: ClientMsg = serde_json::from_str(
            r#"{"t":"edit","rev":4,"op":{"op":"move","profile":"home","orientation":"portrait","folder":["apps"],"id":"home/apps/a","pos":[1,2]}}"#,
        )
        .unwrap();
        let ClientMsg::Edit { rev: 4, op: crate::edit::EditOp::Move { target, id, pos } } = m else { panic!("{m:?}") };
        assert_eq!((target.profile.as_str(), target.folder, id.as_str(), pos), ("home", vec!["apps".to_string()], "home/apps/a", [1, 2]));
        let m: ClientMsg = serde_json::from_str(
            r#"{"t":"edit","rev":1,"op":{"op":"set_theme","scope":"device","preset":"moss","patch":{}}}"#,
        )
        .unwrap();
        assert!(matches!(m, ClientMsg::Edit { op: crate::edit::EditOp::SetTheme { .. }, .. }));
    }

    #[test]
    fn server_msgs_are_tagged() {
        let v = serde_json::to_value(ServerMsg::banner("error", "x")).unwrap();
        assert_eq!(v["t"], "banner");
        assert_eq!(v["level"], "error");
        let v = serde_json::to_value(ServerMsg::Haptic { pattern: "buzz".into() }).unwrap();
        assert_eq!(v["t"], "haptic");
        let v = serde_json::to_value(ServerMsg::EditResult { ok: false, msg: Some("x".into()), rev: None, can_undo: true }).unwrap();
        assert_eq!(v, serde_json::json!({"t":"edit_result","ok":false,"msg":"x","can_undo":true}));
        let v = serde_json::to_value(ServerMsg::EditResult { ok: true, msg: None, rev: Some(7), can_undo: true }).unwrap();
        assert_eq!(v, serde_json::json!({"t":"edit_result","ok":true,"rev":7,"can_undo":true}));
        let row = crate::procs::ProcRow { pid: 9, name: "a.exe".into(), cpu: 1.5, ram_mb: 20.0, gpu: 0.0, protected: false };
        let v = serde_json::to_value(ServerMsg::Processes { rows: vec![row] }).unwrap();
        assert_eq!(
            v,
            serde_json::json!({"t":"processes","rows":[{"pid":9,"name":"a.exe","cpu":1.5,"ram_mb":20.0,"gpu":0.0,"protected":false}]})
        );
        let v = serde_json::to_value(ServerMsg::Lyrics {
            track_key: "a\u{1f}b\u{1f}3".into(),
            synced: Some("[00:01.00]x".into()),
            plain: None,
            status: crate::lyrics::Status::Ok,
        })
        .unwrap();
        assert_eq!(
            v,
            serde_json::json!({"t":"lyrics","track_key":"a\u{1f}b\u{1f}3","synced":"[00:01.00]x","plain":null,"status":"ok"})
        );
        let v = serde_json::to_value(ServerMsg::KillResult { pid: 9, ok: false }).unwrap();
        assert_eq!(v, serde_json::json!({"t":"kill_result","pid":9,"ok":false}));
    }
}
