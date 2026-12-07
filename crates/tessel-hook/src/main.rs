//! `tessel-hook status|permission` — called by Claude Code hooks. Reads the hook JSON on stdin and
//! POSTs it to the Tessel host's loopback listener. For `permission` it prints the decision JSON
//! Claude Code expects. Any failure (host down, timeout, bad reply) → exit 0 with empty stdout, so
//! Claude Code falls back to its normal terminal prompt. Never auto-allows.
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

const DEFAULT_PORT: u16 = 7421;
/// A refused loopback connect takes ~2 s on Windows (SYN retry), so a down host always burns the
/// whole timeout. A live listener accepts in well under 1 ms. Status hooks run around every tool
/// call, so they get a tight limit; permission keeps more slack.
const STATUS_CONNECT_TIMEOUT: Duration = Duration::from_millis(50);
const PERMISSION_CONNECT_TIMEOUT: Duration = Duration::from_millis(300);
const STATUS_TIMEOUT: Duration = Duration::from_millis(200);
/// The host answers within 20 s; this only guards against a wedged host.
const PERMISSION_TIMEOUT: Duration = Duration::from_secs(22);
const DENY_MESSAGE: &str = "Denied from Tessel deck";

fn main() {
    // Every path exits 0; only a recognised decision writes to stdout.
    if let Some(out) = run() {
        let mut stdout = std::io::stdout();
        let _ = stdout.write_all(out.as_bytes());
        let _ = stdout.flush();
    }
}

fn run() -> Option<String> {
    let event = std::env::args().nth(1)?;
    let (connect, timeout) = match event.as_str() {
        "status" => (STATUS_CONNECT_TIMEOUT, STATUS_TIMEOUT),
        "permission" => (PERMISSION_CONNECT_TIMEOUT, PERMISSION_TIMEOUT),
        _ => return None,
    };
    let mut body = Vec::new();
    std::io::stdin().read_to_end(&mut body).ok()?;
    let port = std::env::var("TESSEL_LOOPBACK_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(DEFAULT_PORT);
    let reply = post(port, &format!("/hooks/{event}"), &body, connect, timeout)?;
    if event != "permission" {
        return None;
    }
    let v: serde_json::Value = serde_json::from_slice(&reply).ok()?;
    let decision = match v.get("decision")?.as_str()? {
        "allow" => serde_json::json!({"behavior": "allow"}),
        "deny" => serde_json::json!({"behavior": "deny", "message": DENY_MESSAGE}),
        _ => return None,
    };
    Some(serde_json::json!({"hookSpecificOutput": {"hookEventName": "PermissionRequest", "decision": decision}}).to_string())
}

/// Minimal HTTP/1.1 POST to 127.0.0.1. Returns the body of a 200 reply.
fn post(port: u16, path: &str, body: &[u8], connect: Duration, timeout: Duration) -> Option<Vec<u8>> {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let mut s = TcpStream::connect_timeout(&addr, connect).ok()?;
    s.set_read_timeout(Some(timeout)).ok()?;
    s.set_write_timeout(Some(timeout)).ok()?;
    let head = format!(
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    s.write_all(head.as_bytes()).ok()?;
    s.write_all(body).ok()?;
    let mut resp = Vec::new();
    s.read_to_end(&mut resp).ok()?;
    let split = resp.windows(4).position(|w| w == b"\r\n\r\n")?;
    let status_line = std::str::from_utf8(&resp[..split]).ok()?.lines().next()?;
    if status_line.split_whitespace().nth(1)? != "200" {
        return None;
    }
    Some(resp[split + 4..].to_vec())
}
