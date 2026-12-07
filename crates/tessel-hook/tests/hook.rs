use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::process::{Command, Output, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const HOOK_JSON: &str = r#"{"session_id":"s1","cwd":"C:\\code\\proj","hook_event_name":"PermissionRequest","tool_name":"Bash","tool_input":{"command":"ls"}}"#;

fn run_hook(arg: &str, port: u16, stdin: &str) -> (Output, Duration) {
    let start = Instant::now();
    let mut child = Command::new(env!("CARGO_BIN_EXE_tessel-hook"))
        .arg(arg)
        .env("TESSEL_LOOPBACK_PORT", port.to_string())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(stdin.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    (out, start.elapsed())
}

struct Req {
    path: String,
    host: String,
    body: String,
}

/// One-shot HTTP server: answers the first request with `status` and `body`, reports what it got.
fn fake_host(status: &str, body: &'static str) -> (u16, mpsc::Receiver<Req>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let status = status.to_string();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let (mut s, _) = l.accept().unwrap();
        // One socket handle only: closing a `try_clone()` duplicate on Windows can reset the
        // connection, and the client then loses the response it already received.
        let mut r = BufReader::new(&mut s);
        let mut line = String::new();
        r.read_line(&mut line).unwrap();
        let path = line.split_whitespace().nth(1).unwrap_or("").to_string();
        let (mut host, mut len) = (String::new(), 0usize);
        loop {
            let mut h = String::new();
            r.read_line(&mut h).unwrap();
            let h = h.trim_end();
            if h.is_empty() {
                break;
            }
            let (k, v) = h.split_once(':').unwrap();
            match k.to_ascii_lowercase().as_str() {
                "host" => host = v.trim().to_string(),
                "content-length" => len = v.trim().parse().unwrap(),
                _ => {}
            }
        }
        let mut b = vec![0; len];
        r.read_exact(&mut b).unwrap();
        drop(r);
        tx.send(Req { path, host, body: String::from_utf8(b).unwrap() }).unwrap();
        let resp = format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        s.write_all(resp.as_bytes()).unwrap();
    });
    (port, rx)
}

#[test]
fn host_down_exits_fast_with_empty_stdout() {
    // A port that is bound but never listening: connecting is refused, and while `_held` lives
    // no other test's fake host can be given the same port (a freed port could be).
    let _held = socket2::Socket::new(socket2::Domain::IPV4, socket2::Type::STREAM, None).unwrap();
    _held.bind(&std::net::SocketAddr::from(([127, 0, 0, 1], 0)).into()).unwrap();
    let port = _held.local_addr().unwrap().as_socket().unwrap().port();
    for arg in ["permission", "status"] {
        let (out, took) = run_hook(arg, port, HOOK_JSON);
        assert!(out.status.success(), "{arg}: exit {:?}", out.status);
        assert!(out.stdout.is_empty(), "{arg}: stdout {:?}", String::from_utf8_lossy(&out.stdout));
        assert!(took < Duration::from_secs(1), "{arg}: took {took:?}");
    }
}

#[test]
fn status_host_down_exits_under_200ms() {
    let _held = socket2::Socket::new(socket2::Domain::IPV4, socket2::Type::STREAM, None).unwrap();
    _held.bind(&std::net::SocketAddr::from(([127, 0, 0, 1], 0)).into()).unwrap();
    let port = _held.local_addr().unwrap().as_socket().unwrap().port();
    // Best of three: process spawn time on a busy machine is noise, the connect timeout is not.
    let best = (0..3).map(|_| run_hook("status", port, HOOK_JSON).1).min().unwrap();
    assert!(best < Duration::from_millis(200), "status took {best:?}");
}

#[test]
fn allow_prints_expected_json() {
    let (port, rx) = fake_host("200 OK", r#"{"decision":"allow"}"#);
    let (out, _) = run_hook("permission", port, HOOK_JSON);
    assert!(out.status.success());
    let req = rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(req.path, "/hooks/permission");
    assert_eq!(req.host, format!("127.0.0.1:{port}"));
    assert_eq!(serde_json::from_str::<Value>(&req.body).unwrap()["tool_name"], "Bash");
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        v,
        json!({"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"allow"}}})
    );
}

#[test]
fn deny_prints_message() {
    let (port, _rx) = fake_host("200 OK", r#"{"decision":"deny"}"#);
    let (out, _) = run_hook("permission", port, HOOK_JSON);
    assert!(out.status.success());
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        v,
        json!({"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"deny","message":"Denied from Tessel deck"}}})
    );
}

#[test]
fn none_and_errors_print_nothing() {
    let (port, _rx) = fake_host("200 OK", r#"{"decision":"none"}"#);
    let (out, _) = run_hook("permission", port, HOOK_JSON);
    assert!(out.status.success() && out.stdout.is_empty());
    let (port, _rx) = fake_host("403 Forbidden", "");
    let (out, _) = run_hook("permission", port, HOOK_JSON);
    assert!(out.status.success() && out.stdout.is_empty());
}

#[test]
fn status_posts_to_status_route() {
    let (port, rx) = fake_host("204 No Content", "");
    let (out, _) = run_hook("status", port, r#"{"session_id":"s1","hook_event_name":"Stop"}"#);
    assert!(out.status.success() && out.stdout.is_empty());
    let req = rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(req.path, "/hooks/status");
    assert_eq!(serde_json::from_str::<Value>(&req.body).unwrap()["hook_event_name"], "Stop");
}
