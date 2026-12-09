//! CORS on the LAN listener: the Tauri app's webview (origin `http://tauri.localhost`) calls the
//! host by absolute URL. Only the Tauri origins are allowed; the loopback listener has no CORS.
use std::net::SocketAddr;
use tessel_host::server::spawn_test;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

/// Raw request; returns (status, lower-cased response head, body).
async fn raw(addr: SocketAddr, req: String) -> (u16, String, String) {
    let mut s = TcpStream::connect(addr).await.unwrap();
    s.write_all(req.as_bytes()).await.unwrap();
    let mut buf = Vec::new();
    s.read_to_end(&mut buf).await.unwrap();
    let text = String::from_utf8_lossy(&buf).into_owned();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let status = head.split(' ').nth(1).unwrap().parse().unwrap();
    (status, head.to_ascii_lowercase(), body.to_string())
}

async fn preflight(addr: SocketAddr, path: &str, origin: &str) -> (u16, String) {
    let req = format!(
        "OPTIONS {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nOrigin: {origin}\r\n\
         Access-Control-Request-Method: POST\r\nAccess-Control-Request-Headers: content-type\r\n\r\n"
    );
    let (status, head, _) = raw(addr, req).await;
    (status, head)
}

async fn pair_from(addr: SocketAddr, code: &str, origin: &str) -> (u16, String, String) {
    let body = format!(r#"{{"code":"{code}","name":"Tab"}}"#);
    let req = format!(
        "POST /api/pair HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nOrigin: {origin}\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    raw(addr, req).await
}

#[tokio::test]
async fn preflight_allows_tauri_origins() {
    let dir = tempfile::tempdir().unwrap();
    let h = spawn_test(dir.path()).await;
    for origin in ["http://tauri.localhost", "https://tauri.localhost", "tauri://localhost"] {
        let (status, head) = preflight(h.lan, "/api/pair", origin).await;
        assert!((200..300).contains(&status), "{origin}: {status}");
        assert!(head.contains(&format!("access-control-allow-origin: {origin}")), "{origin}: {head}");
        assert!(head.contains("access-control-allow-methods:"), "{head}");
        assert!(head.contains("post"), "{head}");
        assert!(head.contains("access-control-allow-headers: content-type"), "{head}");
    }
}

#[tokio::test]
async fn preflight_rejects_other_origins() {
    let dir = tempfile::tempdir().unwrap();
    let h = spawn_test(dir.path()).await;
    for origin in ["http://evil.example", "http://tauri.localhost.evil.example", "null"] {
        let (_, head) = preflight(h.lan, "/api/pair", origin).await;
        assert!(!head.contains("access-control-allow-origin"), "{origin}: {head}");
    }
}

#[tokio::test]
async fn pair_and_whoami_from_app_origin() {
    let dir = tempfile::tempdir().unwrap();
    let h = spawn_test(dir.path()).await;
    let (status, head, body) = pair_from(h.lan, &h.pair_code, "http://tauri.localhost").await;
    assert_eq!(status, 200, "{body}");
    assert!(head.contains("access-control-allow-origin: http://tauri.localhost"), "{head}");
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    let token = v["token"].as_str().unwrap().to_string();

    let req = format!(
        "GET /api/whoami?token={token} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\nOrigin: http://tauri.localhost\r\n\r\n",
        h.lan
    );
    let (status, head, _) = raw(h.lan, req).await;
    assert_eq!(status, 204);
    assert!(head.contains("access-control-allow-origin: http://tauri.localhost"), "{head}");

    // The WebSocket upgrade with the app's Origin and a valid token still works.
    let mut s = TcpStream::connect(h.lan).await.unwrap();
    let req = format!(
        "GET /ws?token={token} HTTP/1.1\r\nHost: {}\r\nConnection: Upgrade\r\nOrigin: http://tauri.localhost\r\n\
         Upgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n",
        h.lan
    );
    s.write_all(req.as_bytes()).await.unwrap();
    let mut buf = [0u8; 12];
    s.read_exact(&mut buf).await.unwrap();
    assert_eq!(&buf[9..12], b"101");

    // A bad token is still refused whatever the origin: CORS is not the auth boundary.
    let req = format!(
        "GET /api/whoami?token=nope HTTP/1.1\r\nHost: {}\r\nConnection: close\r\nOrigin: http://tauri.localhost\r\n\r\n",
        h.lan
    );
    assert_eq!(raw(h.lan, req).await.0, 401);
}

#[tokio::test]
async fn loopback_listener_has_no_cors() {
    let dir = tempfile::tempdir().unwrap();
    let h = spawn_test(dir.path()).await;
    let (status, head) = preflight(h.lo, "/api/pair-code", "http://tauri.localhost").await;
    assert_eq!(status, 403); // the DNS-rebinding guard rejects foreign origins
    assert!(!head.contains("access-control-allow-origin"), "{head}");
}

/// Album art: readable on a canvas from the app origin (CORS + CORP), token required, app origins only.
#[tokio::test]
async fn art_is_served_for_canvas_reads() {
    use std::sync::Arc;
    use tessel_host::widgets::now_playing::{MediaInfo, MediaSource, NowPlaying};
    use tessel_host::widgets::{BoxFut, WidgetSource};

    struct One(Vec<u8>);
    impl MediaSource for One {
        fn current(&self) -> BoxFut<'_, anyhow::Result<Option<MediaInfo>>> {
            let art = Some(Arc::new(self.0.clone()));
            Box::pin(async move { Ok(Some(MediaInfo { title: "t".into(), art, ..Default::default() })) })
        }
        fn changed(&self) -> Arc<tokio::sync::Notify> {
            Arc::default()
        }
    }

    let dir = tempfile::tempdir().unwrap();
    let h = spawn_test(dir.path()).await;
    let mut png = std::io::Cursor::new(vec![]);
    image::RgbImage::from_pixel(8, 8, image::Rgb([200, 30, 30])).write_to(&mut png, image::ImageFormat::Png).unwrap();
    let mut np = NowPlaying::new(Arc::new(One(png.into_inner()))).with_store(h.state.art.clone());
    let hash = np.poll().await.unwrap()["art_hash"].as_str().unwrap().to_string();

    let (_, _, body) = pair_from(h.lan, &h.pair_code, "http://tauri.localhost").await;
    let token = serde_json::from_str::<serde_json::Value>(&body).unwrap()["token"].as_str().unwrap().to_string();
    let get = |path: String, origin: &str| {
        format!("GET {path} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\nOrigin: {origin}\r\n\r\n", h.lan)
    };
    let (status, head, _) = raw(h.lan, get(format!("/art/{hash}?token={token}"), "http://tauri.localhost")).await;
    assert_eq!(status, 200, "{head}");
    assert!(head.contains("content-type: image/jpeg"), "{head}");
    assert!(head.contains("access-control-allow-origin: http://tauri.localhost"), "{head}");
    assert!(head.contains("cross-origin-resource-policy: cross-origin"), "{head}");
    // Another origin gets no CORS grant.
    let (_, head, _) = raw(h.lan, get(format!("/art/{hash}?token={token}"), "http://evil.example")).await;
    assert!(!head.contains("access-control-allow-origin"), "{head}");
    // No token, or an art hash that is not current.
    assert_eq!(raw(h.lan, get(format!("/art/{hash}"), "http://tauri.localhost")).await.0, 401);
    assert_eq!(raw(h.lan, get(format!("/art/{hash}?token=wrong"), "http://tauri.localhost")).await.0, 401);
    assert_eq!(raw(h.lan, get(format!("/art/0000?token={token}"), "http://tauri.localhost")).await.0, 404);
}
