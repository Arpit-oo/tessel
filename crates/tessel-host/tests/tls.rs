//! M2c: the app's TLS listener serves the same deck as the plain LAN port, with the same auth,
//! under a key that stays the same across restarts.
use futures_util::StreamExt;
use std::net::SocketAddr;
use std::time::Duration;
use tessel_host::server::{spawn_test, TestHost};
use tessel_relay::{connect_pinned, connector, ConnectError, Fingerprint};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;

const T: Duration = Duration::from_secs(5);

async fn exchange<S: AsyncRead + AsyncWrite + Unpin>(mut s: S, addr: SocketAddr, method: &str, path: &str, body: &str) -> (u16, String) {
    let req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    s.write_all(req.as_bytes()).await.unwrap();
    let mut buf = Vec::new();
    let _ = s.read_to_end(&mut buf).await; // a TLS peer may close without close_notify
    let text = String::from_utf8_lossy(&buf).into_owned();
    let status = text.split(' ').nth(1).unwrap().parse().unwrap();
    (status, text.split("\r\n\r\n").nth(1).unwrap_or("").to_string())
}

async fn https(h: &TestHost, method: &str, path: &str, body: &str) -> (u16, String) {
    let s = connect_pinned(&connector(h.fp), "127.0.0.1", h.tls.port(), T).await.unwrap();
    exchange(s, h.tls, method, path, body).await
}

async fn http(addr: SocketAddr, method: &str, path: &str, body: &str) -> (u16, String) {
    exchange(TcpStream::connect(addr).await.unwrap(), addr, method, path, body).await
}

fn json(s: &str) -> serde_json::Value {
    serde_json::from_str(s).unwrap()
}

#[tokio::test]
async fn pair_and_deck_over_tls() {
    let dir = tempfile::tempdir().unwrap();
    let h = spawn_test(dir.path()).await;
    let (status, body) = https(&h, "POST", "/api/pair", &format!(r#"{{"code":"{}","name":"Tab"}}"#, h.pair_code)).await;
    assert_eq!(status, 200, "{body}");
    let v = json(&body);
    let token = v["token"].as_str().unwrap().to_string();
    assert_eq!(v["fp"].as_str(), Some(h.fp.to_b64url().as_str()));
    assert_eq!(v["tls_port"].as_u64(), Some(h.tls.port() as u64));
    let id = v["id"].as_str().unwrap();
    assert!(id.len() >= 16, "{id}");

    // Same auth as the plain port.
    assert_eq!(https(&h, "GET", &format!("/api/whoami?token={token}"), "").await.0, 204);
    assert_eq!(https(&h, "GET", "/api/whoami?token=nope", "").await.0, 401);
    assert_eq!(https(&h, "POST", r#"/api/pair"#, r#"{"code":"000000","name":"x"}"#).await.0, 403);

    // The deck WebSocket over TLS: snapshot on connect.
    let tls = connect_pinned(&connector(h.fp), "127.0.0.1", h.tls.port(), T).await.unwrap();
    let (mut ws, _) = tokio_tungstenite::client_async(format!("ws://{}/ws?token={token}", h.tls), tls).await.unwrap();
    let first = tokio::time::timeout(T, async {
        loop {
            let m = ws.next().await.unwrap().unwrap();
            if let Ok(t) = m.to_text() {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(t) {
                    if v["t"] == "snapshot" {
                        return v;
                    }
                }
            }
        }
    })
    .await
    .expect("no snapshot over TLS");
    assert!(first["tiles"].is_array(), "{first}");

    // Without a token: 401, as on the plain port.
    let tls = connect_pinned(&connector(h.fp), "127.0.0.1", h.tls.port(), T).await.unwrap();
    let err = tokio_tungstenite::client_async(format!("ws://{}/ws", h.tls), tls).await.err().unwrap();
    assert!(err.to_string().contains("401"), "{err}");
}

#[tokio::test]
async fn plain_lan_port_unchanged_and_reports_fingerprint() {
    let dir = tempfile::tempdir().unwrap();
    let h = spawn_test(dir.path()).await;
    let (status, body) = http(h.lan, "POST", "/api/pair", &format!(r#"{{"code":"{}","name":"Browser"}}"#, h.pair_code)).await;
    assert_eq!(status, 200);
    let v = json(&body);
    let token = v["token"].as_str().unwrap();
    assert_eq!(token.len(), 64);
    assert_eq!(v["fp"].as_str(), Some(h.fp.to_b64url().as_str()));
    assert_eq!(http(h.lan, "GET", &format!("/api/whoami?token={token}"), "").await.0, 204);
    // A token from the plain port works on TLS too: one device, either transport.
    assert_eq!(https(&h, "GET", &format!("/api/whoami?token={token}"), "").await.0, 204);
}

#[tokio::test]
async fn another_pin_cannot_connect() {
    let dir = tempfile::tempdir().unwrap();
    let h = spawn_test(dir.path()).await;
    let wrong = Fingerprint([7; 32]);
    let err = connect_pinned(&connector(wrong), "127.0.0.1", h.tls.port(), T).await.err().unwrap();
    assert!(matches!(err, ConnectError::WrongKey), "{err}");
}

#[tokio::test]
async fn fingerprint_and_id_survive_restart() {
    let dir = tempfile::tempdir().unwrap();
    let (fp1, id1) = {
        let h = spawn_test(dir.path()).await;
        (h.fp, h.state.secure.get().unwrap().id.clone())
    };
    // A second host on the same config dir (as after a restart) presents the same key and id.
    let h = spawn_test(dir.path()).await;
    assert_eq!(h.fp, fp1);
    assert_eq!(h.state.secure.get().unwrap().id, id1);
    assert!(connect_pinned(&connector(fp1), "127.0.0.1", h.tls.port(), T).await.is_ok());
    // The pair page (loopback) shows the pin in its QR link.
    let (status, html) = {
        let addr = h.lo;
        let mut s = TcpStream::connect(addr).await.unwrap();
        let req = format!("GET /pair HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n");
        s.write_all(req.as_bytes()).await.unwrap();
        let mut buf = Vec::new();
        s.read_to_end(&mut buf).await.unwrap();
        let text = String::from_utf8_lossy(&buf).into_owned();
        (text.split(' ').nth(1).unwrap().to_string(), text)
    };
    assert_eq!(status, "200");
    assert!(html.contains(&format!("&fp={}&id={id1}&tls={}", fp1.to_b64url(), h.tls.port())));
}
