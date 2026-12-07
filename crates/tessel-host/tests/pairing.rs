use std::net::SocketAddr;
use tessel_host::server::spawn_test;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

/// Minimal HTTP/1.1 client: returns (status, body).
async fn http(addr: SocketAddr, method: &str, path: &str, extra: &str, body: &str) -> (u16, String) {
    let mut s = TcpStream::connect(addr).await.unwrap();
    let req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n{extra}\r\n{body}",
        body.len()
    );
    s.write_all(req.as_bytes()).await.unwrap();
    let mut buf = Vec::new();
    s.read_to_end(&mut buf).await.unwrap();
    let text = String::from_utf8_lossy(&buf).into_owned();
    let status = text.split(' ').nth(1).unwrap().parse().unwrap();
    let body = text.split("\r\n\r\n").nth(1).unwrap_or("").to_string();
    (status, body)
}

async fn pair(addr: SocketAddr, code: &str) -> (u16, String) {
    http(addr, "POST", "/api/pair", "", &format!(r#"{{"code":"{code}","name":"Pixel"}}"#)).await
}

fn token_of(body: &str) -> String {
    let v: serde_json::Value = serde_json::from_str(body).unwrap();
    v["token"].as_str().unwrap().to_string()
}

/// Raw upgrade request; reads only the response head (the socket stays open on success).
async fn ws_upgrade_status(addr: SocketAddr, token: &str) -> u16 {
    let mut s = TcpStream::connect(addr).await.unwrap();
    let req = format!(
        "GET /ws?token={token} HTTP/1.1\r\nHost: {addr}\r\nConnection: Upgrade\r\n{WS_HEADERS}\r\n"
    );
    s.write_all(req.as_bytes()).await.unwrap();
    let mut buf = [0u8; 12];
    s.read_exact(&mut buf).await.unwrap();
    String::from_utf8_lossy(&buf).split(' ').nth(1).unwrap().parse().unwrap()
}

const WS_HEADERS: &str =
    "Upgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n";

#[tokio::test]
async fn pair_with_code_gives_token() {
    let dir = tempfile::tempdir().unwrap();
    let h = spawn_test(dir.path()).await;
    let (status, body) = pair(h.lan, &h.pair_code).await;
    assert_eq!(status, 200);
    let token = token_of(&body);
    assert_eq!(token.len(), 64);
    assert!(h.state.devices.verify(&token).is_some());
    assert!(h.state.devices.verify("nope").is_none());
    // Persisted hashed, not in plaintext.
    let saved = std::fs::read_to_string(dir.path().join("devices.toml")).unwrap();
    assert!(saved.contains("Pixel") && !saved.contains(&token));
    // Token authenticates the websocket upgrade.
    assert_eq!(ws_upgrade_status(h.lan, &token).await, 101);
}

#[tokio::test]
async fn code_is_single_use() {
    let dir = tempfile::tempdir().unwrap();
    let h = spawn_test(dir.path()).await;
    assert_eq!(pair(h.lan, &h.pair_code).await.0, 200);
    assert_eq!(pair(h.lan, &h.pair_code).await.0, 403);
    // A fresh, different code is available afterwards.
    let (status, body) = http(h.lo, "GET", "/api/pair-code", "", "").await;
    assert_eq!(status, 200);
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    let fresh = v["code"].as_str().unwrap();
    assert_eq!(fresh.len(), 6);
    assert!(v["expires_in_s"].as_u64().unwrap() > 0);
    assert_eq!(pair(h.lan, fresh).await.0, 200);
}

#[tokio::test]
async fn five_wrong_tries_lock_out() {
    let dir = tempfile::tempdir().unwrap();
    let h = spawn_test(dir.path()).await;
    let wrong = if h.pair_code == "000000" { "000001" } else { "000000" };
    for _ in 0..5 {
        assert_eq!(pair(h.lan, wrong).await.0, 403);
    }
    assert_eq!(pair(h.lan, &h.pair_code).await.0, 429);
}

#[tokio::test]
async fn ws_without_token_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let h = spawn_test(dir.path()).await;
    assert_eq!(http(h.lan, "GET", "/ws", WS_HEADERS, "").await.0, 401);
    assert_eq!(http(h.lan, "GET", "/ws?token=bogus", WS_HEADERS, "").await.0, 401);
}

#[tokio::test]
async fn loopback_route_not_on_lan() {
    let dir = tempfile::tempdir().unwrap();
    let h = spawn_test(dir.path()).await;
    assert_eq!(http(h.lan, "GET", "/api/pair-code", "", "").await.0, 404);
    assert_eq!(http(h.lo, "GET", "/api/pair-code", "", "").await.0, 200);
}

#[tokio::test]
async fn root_serves_placeholder_without_client() {
    let dir = tempfile::tempdir().unwrap();
    let h = spawn_test(dir.path()).await;
    let (status, body) = http(h.lan, "GET", "/", "", "").await;
    assert_eq!(status, 200);
    assert!(body.contains("client not built"));
}

#[tokio::test]
async fn loopback_rejects_foreign_host_header() {
    let dir = tempfile::tempdir().unwrap();
    let h = spawn_test(dir.path()).await;
    assert_eq!(http_host(h.lo, "evil.example:80", "", "/api/pair-code").await.0, 403);
    assert_eq!(http_host(h.lo, &h.lo.to_string(), "", "/api/pair-code").await.0, 200);
}

#[tokio::test]
async fn loopback_rejects_foreign_origin() {
    let dir = tempfile::tempdir().unwrap();
    let h = spawn_test(dir.path()).await;
    let host = h.lo.to_string();
    assert_eq!(http_host(h.lo, &host, "Origin: http://evil.example\r\n", "/api/pair-code").await.0, 403);
    let wrong_port = format!("Origin: http://127.0.0.1:{}\r\n", h.lo.port() + 1);
    assert_eq!(http_host(h.lo, &host, &wrong_port, "/api/pair-code").await.0, 403);
}

#[tokio::test]
async fn loopback_allows_same_origin() {
    let dir = tempfile::tempdir().unwrap();
    let h = spawn_test(dir.path()).await;
    let host = h.lo.to_string();
    let o = format!("Origin: http://127.0.0.1:{}\r\n", h.lo.port());
    assert_eq!(http_host(h.lo, &host, &o, "/api/pair-code").await.0, 200);
    let o = format!("Origin: http://localhost:{}\r\n", h.lo.port());
    assert_eq!(http_host(h.lo, &format!("localhost:{}", h.lo.port()), &o, "/api/pair-code").await.0, 200);
}

/// GET with an explicit Host header.
async fn http_host(addr: SocketAddr, host: &str, extra: &str, path: &str) -> (u16, String) {
    let mut s = TcpStream::connect(addr).await.unwrap();
    let req = format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n{extra}\r\n");
    s.write_all(req.as_bytes()).await.unwrap();
    let mut buf = Vec::new();
    s.read_to_end(&mut buf).await.unwrap();
    let text = String::from_utf8_lossy(&buf).into_owned();
    (text.split(' ').nth(1).unwrap().parse().unwrap(), text)
}

/// Browsers cannot read the status of a failed WebSocket handshake; the client asks this instead.
#[tokio::test]
async fn whoami_rejects_bad_token() {
    let dir = tempfile::tempdir().unwrap();
    let h = spawn_test(dir.path()).await;
    let token = token_of(&pair(h.lan, &h.pair_code).await.1);
    assert_eq!(http(h.lan, "GET", &format!("/api/whoami?token={token}"), "", "").await.0, 204);
    assert_eq!(http(h.lan, "GET", "/api/whoami?token=bogus", "", "").await.0, 401);
    assert_eq!(http(h.lan, "GET", "/api/whoami", "", "").await.0, 401);
}
