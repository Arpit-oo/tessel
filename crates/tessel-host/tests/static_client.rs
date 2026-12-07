//! The embedded client on the LAN listener, the dev override from disk, and the loopback pair page.
use std::net::SocketAddr;
use tessel_host::server::{spawn_test, spawn_test_with_client};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

struct Resp {
    status: u16,
    head: String,
    body: Vec<u8>,
}

impl Resp {
    fn header(&self, name: &str) -> Option<String> {
        self.head.lines().find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.eq_ignore_ascii_case(name).then(|| v.trim().to_string())
        })
    }
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

/// GET with extra header lines; Host defaults to the address.
async fn get(addr: SocketAddr, path: &str, extra: &str) -> Resp {
    let mut s = TcpStream::connect(addr).await.unwrap();
    let req = format!("GET {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n{extra}\r\n");
    s.write_all(req.as_bytes()).await.unwrap();
    let mut buf = Vec::new();
    s.read_to_end(&mut buf).await.unwrap();
    let split = buf.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let head = String::from_utf8_lossy(&buf[..split]).into_owned();
    let status = head.split(' ').nth(1).unwrap().parse().unwrap();
    let mut body = buf[split + 4..].to_vec();
    if head.to_ascii_lowercase().contains("transfer-encoding: chunked") {
        body = dechunk(&body);
    }
    Resp { status, head, body }
}

fn dechunk(mut b: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let eol = b.windows(2).position(|w| w == b"\r\n").unwrap();
        let n = usize::from_str_radix(std::str::from_utf8(&b[..eol]).unwrap().trim(), 16).unwrap();
        if n == 0 {
            return out;
        }
        out.extend_from_slice(&b[eol + 2..eol + 2 + n]);
        b = &b[eol + 2 + n + 2..];
    }
}

/// Name of a built asset in `client/dist/assets` matching `prefix*.ext`.
fn asset(prefix: &str, ext: &str) -> String {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../client/dist/assets");
    std::fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .find(|n| n.starts_with(prefix) && n.ends_with(ext))
        .unwrap_or_else(|| panic!("no {prefix}*{ext} in client/dist/assets"))
}

#[tokio::test]
async fn root_serves_embedded_index() {
    let dir = tempfile::tempdir().unwrap();
    let h = spawn_test(dir.path()).await;
    let r = get(h.lan, "/", "").await;
    assert_eq!(r.status, 200);
    assert!(r.header("content-type").unwrap().starts_with("text/html"));
    assert!(r.text().contains("<div id=\"app\">"));
    assert_eq!(r.header("cache-control").as_deref(), Some("no-cache"));
}

#[tokio::test]
async fn unknown_paths_fall_back_to_index() {
    let dir = tempfile::tempdir().unwrap();
    let h = spawn_test(dir.path()).await;
    let r = get(h.lan, "/some/deep/route", "").await;
    assert_eq!(r.status, 200);
    assert!(r.text().contains("<div id=\"app\">"));
}

#[tokio::test]
async fn missing_asset_is_404_not_index() {
    let dir = tempfile::tempdir().unwrap();
    let h = spawn_test(dir.path()).await;
    assert_eq!(get(h.lan, "/assets/nope-123.js", "").await.status, 404);
}

#[tokio::test]
async fn hashed_assets_are_immutable_with_mime() {
    let dir = tempfile::tempdir().unwrap();
    let h = spawn_test(dir.path()).await;
    let js = asset("index-", ".js");
    let r = get(h.lan, &format!("/assets/{js}"), "").await;
    assert_eq!(r.status, 200);
    assert!(r.header("content-type").unwrap().contains("javascript"));
    assert!(r.header("cache-control").unwrap().contains("immutable"));
    let on_disk = std::fs::read(format!("{}/../../client/dist/assets/{js}", env!("CARGO_MANIFEST_DIR"))).unwrap();
    assert_eq!(r.body, on_disk);
}

#[tokio::test]
async fn assets_are_compressed_when_accepted() {
    let dir = tempfile::tempdir().unwrap();
    let h = spawn_test(dir.path()).await;
    let js = asset("lucide-", ".js");
    let r = get(h.lan, &format!("/assets/{js}"), "Accept-Encoding: br, gzip\r\n").await;
    assert_eq!(r.status, 200);
    assert_eq!(r.header("content-encoding").as_deref(), Some("br"));
    let size = std::fs::metadata(format!("{}/../../client/dist/assets/{js}", env!("CARGO_MANIFEST_DIR"))).unwrap().len();
    assert!((r.body.len() as u64) < size / 3, "{} vs {size}", r.body.len());
    let r = get(h.lan, &format!("/assets/{js}"), "Accept-Encoding: gzip\r\n").await;
    assert_eq!(r.header("content-encoding").as_deref(), Some("gzip"));
}

#[tokio::test]
async fn client_dir_override_serves_from_disk() {
    let dir = tempfile::tempdir().unwrap();
    let client = tempfile::tempdir().unwrap();
    std::fs::write(client.path().join("index.html"), "<p>dev build</p>").unwrap();
    std::fs::write(client.path().join("x.css"), "body{}").unwrap();
    let h = spawn_test_with_client(dir.path(), Some(client.path().to_path_buf())).await;
    assert_eq!(get(h.lan, "/", "").await.text(), "<p>dev build</p>");
    assert_eq!(get(h.lan, "/x.css", "").await.text(), "body{}");
    assert_eq!(get(h.lan, "/spa/route", "").await.text(), "<p>dev build</p>");
    // Same asset rules as the embedded client.
    std::fs::create_dir_all(client.path().join("assets")).unwrap();
    std::fs::write(client.path().join("assets/a.js"), "let a;").unwrap();
    assert_eq!(get(h.lan, "/assets/a.js", "").await.text(), "let a;");
    assert_eq!(get(h.lan, "/assets/missing.js", "").await.status, 404);
}

#[tokio::test]
async fn pair_page_on_loopback_shows_qr_and_code() {
    let dir = tempfile::tempdir().unwrap();
    let h = spawn_test(dir.path()).await;
    let code = h.state.pairing.current().0;
    let r = get(h.lo, "/pair", "").await;
    assert_eq!(r.status, 200);
    assert!(r.header("content-type").unwrap().starts_with("text/html"));
    let page = r.text();
    assert!(page.contains("<svg"), "QR svg missing");
    assert!(page.contains(&code), "code missing");
    assert!(page.contains(&format!(":{}/#pair={code}", h.lan.port())), "LAN pair URL missing");
    assert!(page.contains("/api/pair-code"), "refresh poll missing");
    assert!(page.contains("Plus Jakarta Sans"));
}

#[tokio::test]
async fn pair_page_font_is_served_on_loopback() {
    let dir = tempfile::tempdir().unwrap();
    let h = spawn_test(dir.path()).await;
    let font = asset("plus-jakarta-sans-latin-700-normal-", ".woff2");
    assert!(get(h.lo, "/pair", "").await.text().contains(&font));
    let r = get(h.lo, &format!("/assets/{font}"), "").await;
    assert_eq!(r.status, 200);
    assert!(r.header("content-type").unwrap().contains("woff2"));
}

#[tokio::test]
async fn pair_page_not_on_lan_and_guarded_on_loopback() {
    let dir = tempfile::tempdir().unwrap();
    let h = spawn_test(dir.path()).await;
    let code = h.state.pairing.current().0;
    // On the LAN the path is just the SPA (no code leaks).
    assert!(!get(h.lan, "/pair", "").await.text().contains(&code));
    // Loopback keeps its Origin check.
    assert_eq!(get(h.lo, "/pair", "Origin: http://evil.example\r\n").await.status, 403);
}
