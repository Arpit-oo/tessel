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
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum ClientMsg {
    Press { tile: String, kind: PressKind },
    Nav { cmd: NavMsg },
    Visible { widgets: Vec<String> },
    AgentDecision { req_id: String, allow: bool },
    Slider { tile: String, value: f32 },
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum ServerMsg {
    Snapshot(Box<Snapshot>),
    Widget { tile: String, data: serde_json::Value },
    /// Claude Code sessions and permission cards (pending and timed out).
    Agents { sessions: Vec<AgentSession>, pending: Vec<Pending> },
    Banner { level: String, text: String },
    Haptic { pattern: String },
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
    }

    #[test]
    fn server_msgs_are_tagged() {
        let v = serde_json::to_value(ServerMsg::banner("error", "x")).unwrap();
        assert_eq!(v["t"], "banner");
        assert_eq!(v["level"], "error");
        let v = serde_json::to_value(ServerMsg::Haptic { pattern: "buzz".into() }).unwrap();
        assert_eq!(v["t"], "haptic");
    }
}
