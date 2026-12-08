//! `POST /api/unpair?token=`: revoke this device's token and close its live sessions.
use futures_util::StreamExt;
use std::net::SocketAddr;
use std::time::Duration;
use tessel_host::server::spawn_test;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

async fn status(addr: SocketAddr, method: &str, path: &str) -> u16 {
    let mut s = TcpStream::connect(addr).await.unwrap();
    let req = format!("{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nContent-Length: 0\r\n\r\n");
    s.write_all(req.as_bytes()).await.unwrap();
    let mut buf = Vec::new();
    s.read_to_end(&mut buf).await.unwrap();
    String::from_utf8_lossy(&buf).split(' ').nth(1).unwrap().parse().unwrap()
}

#[tokio::test]
async fn unpair_revokes_token_and_closes_sessions() {
    let dir = tempfile::tempdir().unwrap();
    let h = spawn_test(dir.path()).await;
    let (_, token) = h.state.devices.add("Tab").unwrap();
    let (_, other) = h.state.devices.add("Other").unwrap();
    assert_eq!(status(h.lan, "GET", &format!("/api/whoami?token={token}")).await, 204);

    let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://{}/ws?token={token}", h.lan)).await.unwrap();
    let (mut ws_other, _) = tokio_tungstenite::connect_async(format!("ws://{}/ws?token={other}", h.lan)).await.unwrap();

    assert_eq!(status(h.lan, "POST", &format!("/api/unpair?token={token}")).await, 204);
    assert_eq!(status(h.lan, "GET", &format!("/api/whoami?token={token}")).await, 401);
    assert_eq!(status(h.lan, "POST", &format!("/api/unpair?token={token}")).await, 401);

    // The socket for that device ends within a second.
    let closed = tokio::time::timeout(Duration::from_secs(1), async {
        while let Some(Ok(_)) = ws.next().await {}
    })
    .await;
    assert!(closed.is_ok(), "ws for the unpaired device stayed open");

    // Another device is untouched.
    assert_eq!(status(h.lan, "GET", &format!("/api/whoami?token={other}")).await, 204);
    let still = tokio::time::timeout(Duration::from_millis(300), ws_other.next()).await;
    assert!(!matches!(still, Ok(None) | Ok(Some(Err(_)))), "other device's socket was closed");
}

#[tokio::test]
async fn unpair_with_unknown_token_is_401() {
    let dir = tempfile::tempdir().unwrap();
    let h = spawn_test(dir.path()).await;
    assert_eq!(status(h.lan, "POST", "/api/unpair?token=bogus").await, 401);
    assert_eq!(status(h.lan, "POST", "/api/unpair").await, 401);
}
