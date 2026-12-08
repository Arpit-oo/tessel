//! Wallpaper / card image upload and serving.
use std::net::SocketAddr;
use tessel_host::server::spawn_test;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

/// Raw request; returns (status, lower-cased head, body bytes). Write errors are ignored: the host
/// may answer (413) and close before the whole body is sent.
async fn raw(addr: SocketAddr, head: String, body: Vec<u8>) -> (u16, String, Vec<u8>) {
    let mut s = TcpStream::connect(addr).await.unwrap();
    let (mut r, mut w) = s.split();
    let send = async {
        let _ = w.write_all(head.as_bytes()).await;
        let _ = w.write_all(&body).await;
    };
    let mut buf = Vec::new();
    let recv = async {
        let _ = r.read_to_end(&mut buf).await;
    };
    tokio::join!(send, recv);
    let at = buf.windows(4).position(|w| w == b"\r\n\r\n").expect("response head");
    let head = String::from_utf8_lossy(&buf[..at]).to_ascii_lowercase();
    let status = head.split(' ').nth(1).unwrap().parse().unwrap();
    (status, head, buf[at + 4..].to_vec())
}

async fn post(addr: SocketAddr, token: &str, body: Vec<u8>) -> (u16, String, Vec<u8>) {
    let head = format!(
        "POST /api/media?token={token} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\
         Content-Type: application/octet-stream\r\nContent-Length: {}\r\n\r\n",
        body.len()
    );
    raw(addr, head, body).await
}

async fn get(addr: SocketAddr, path: &str) -> (u16, String, Vec<u8>) {
    raw(addr, format!("GET {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n"), vec![]).await
}

async fn paired() -> (tempfile::TempDir, tessel_host::server::TestHost, String) {
    let dir = tempfile::tempdir().unwrap();
    let h = spawn_test(dir.path()).await;
    let (_, token) = h.state.devices.add("Tab").unwrap();
    (dir, h, token)
}

fn jpeg(extra: &[u8]) -> Vec<u8> {
    let mut v = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 0x10];
    v.extend_from_slice(extra);
    v
}

fn file_of(body: &[u8]) -> String {
    let v: serde_json::Value = serde_json::from_slice(body).unwrap();
    v["file"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn upload_jpeg_returns_hash_name() {
    let (dir, h, token) = paired().await;
    let bytes = jpeg(b"hello");
    let (status, _, body) = post(h.lan, &token, bytes.clone()).await;
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));
    let file = file_of(&body);
    assert!(file.ends_with(".jpg") && file.len() == 64 + 4, "{file}");
    assert_eq!(std::fs::read(dir.path().join("wallpapers").join(&file)).unwrap(), bytes);

    let (status, head, got) = get(h.lan, &format!("/media/{file}?token={token}")).await;
    assert_eq!(status, 200);
    assert!(head.contains("content-type: image/jpeg"), "{head}");
    assert!(head.contains("cache-control: private, max-age=31536000, immutable"), "{head}");
    assert_eq!(got, bytes);
}

#[tokio::test]
async fn same_bytes_same_name() {
    let (_d, h, token) = paired().await;
    let a = file_of(&post(h.lan, &token, jpeg(b"x")).await.2);
    let b = file_of(&post(h.lan, &token, jpeg(b"x")).await.2);
    let c = file_of(&post(h.lan, &token, jpeg(b"y")).await.2);
    assert_eq!(a, b);
    assert_ne!(a, c);
}

#[tokio::test]
async fn accepts_png_and_webp_rejects_gif_and_text() {
    let (_d, h, token) = paired().await;
    let png = [&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A][..], b"data"].concat();
    assert!(file_of(&post(h.lan, &token, png).await.2).ends_with(".png"));
    let webp = [&b"RIFF"[..], &[1, 2, 3, 4], b"WEBPVP8 "].concat();
    assert!(file_of(&post(h.lan, &token, webp).await.2).ends_with(".webp"));
}

#[tokio::test]
async fn rejects_gif_and_text() {
    let (_d, h, token) = paired().await;
    assert_eq!(post(h.lan, &token, b"GIF89a....".to_vec()).await.0, 415);
    assert_eq!(post(h.lan, &token, b"just some text".to_vec()).await.0, 415);
    assert_eq!(post(h.lan, &token, vec![]).await.0, 415);
    assert_eq!(post(h.lan, "nope", jpeg(b"x")).await.0, 401);
}

#[tokio::test]
async fn rejects_over_15mb() {
    let (_d, h, token) = paired().await;
    let mut big = jpeg(b"");
    big.resize(15 * 1024 * 1024 + 1, 0);
    assert_eq!(post(h.lan, &token, big).await.0, 413);
    let mut ok = jpeg(b"");
    ok.resize(15 * 1024 * 1024, 0);
    assert_eq!(post(h.lan, &token, ok).await.0, 200);
}

#[tokio::test]
async fn serve_requires_token() {
    let (_d, h, token) = paired().await;
    let file = file_of(&post(h.lan, &token, jpeg(b"z")).await.2);
    assert_eq!(get(h.lan, &format!("/media/{file}")).await.0, 401);
    assert_eq!(get(h.lan, &format!("/media/{file}?token=bad")).await.0, 401);
    let missing = format!("{}.png", "0".repeat(64));
    assert_eq!(get(h.lan, &format!("/media/{missing}?token={token}")).await.0, 404);
}

#[tokio::test]
async fn traversal_names_404() {
    let (_d, h, token) = paired().await;
    let upper = format!("{}.jpg", "A".repeat(64));
    let short = format!("{}.jpg", "a".repeat(63));
    let gif = format!("{}.gif", "a".repeat(64));
    for name in ["..%2Fdevices.toml", "%2e%2e%2f%2e%2e%2fdevices.toml", "..%5Cdevices.toml", "x.jpg", &upper, &short, &gif] {
        let (status, _, _) = get(h.lan, &format!("/media/{name}?token={token}")).await;
        assert_eq!(status, 404, "{name}");
    }
}
