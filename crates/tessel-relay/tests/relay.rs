//! Relay behaviour against local TLS servers with their own keys, and a fake mDNS browse.
use futures_util::{SinkExt, StreamExt};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tessel_relay::discover::BoxFuture;
use tessel_relay::{connect_pinned, connector, Candidate, ConnectError, Discover, Fingerprint, Moved, Relay, RelayConfig};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio_rustls::rustls;
use tokio_tungstenite::tungstenite::Message;

#[derive(Clone, Copy)]
enum Mode {
    /// Answers any request with `200` and body `hello from <port>`.
    Http,
    /// WebSocket echo.
    Ws,
}

struct Server {
    port: u16,
    fp: Fingerprint,
    cert: rustls::pki_types::CertificateDer<'static>,
    /// Completed TLS handshakes.
    handshakes: Arc<AtomicUsize>,
}

async fn server(mode: Mode) -> Server {
    let key = rcgen::KeyPair::generate().unwrap();
    let cert = rcgen::CertificateParams::new(vec!["tessel".into()]).unwrap().self_signed(&key).unwrap();
    let fp = Fingerprint::of_cert(cert.der()).unwrap();
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let cfg = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(
            vec![cert.der().clone()],
            rustls::pki_types::PrivateKeyDer::Pkcs8(key.serialize_der().into()),
        )
        .unwrap();
    let (port, handshakes) = serve_tls(cfg, mode).await;
    Server { port, fp, cert: cert.der().clone(), handshakes }
}

async fn serve_tls(cfg: rustls::ServerConfig, mode: Mode) -> (u16, Arc<AtomicUsize>) {
    let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(cfg));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let handshakes = Arc::new(AtomicUsize::new(0));
    let count = handshakes.clone();
    tokio::spawn(async move {
        loop {
            let (tcp, _) = listener.accept().await.unwrap();
            let (acceptor, count) = (acceptor.clone(), count.clone());
            tokio::spawn(async move {
                let Ok(mut tls) = acceptor.accept(tcp).await else { return };
                count.fetch_add(1, Ordering::SeqCst);
                match mode {
                    Mode::Http => {
                        let mut buf = Vec::new();
                        let mut chunk = [0u8; 1024];
                        while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
                            match tls.read(&mut chunk).await {
                                Ok(0) | Err(_) => return,
                                Ok(n) => buf.extend_from_slice(&chunk[..n]),
                            }
                        }
                        let body = format!("hello from {port}");
                        let resp = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
                        let _ = tls.write_all(resp.as_bytes()).await;
                        let _ = tls.shutdown().await;
                    }
                    Mode::Ws => {
                        let Ok(mut ws) = tokio_tungstenite::accept_async(tls).await else { return };
                        while let Some(Ok(m)) = ws.next().await {
                            if m.is_text() || m.is_binary() {
                                let _ = ws.send(m).await;
                            }
                        }
                    }
                }
            });
        }
    });
    (port, handshakes)
}

/// Presents `cert` (someone else's, e.g. copied off the network) but signs the handshake with an
/// unrelated key of its own: it does not hold the certificate's private key.
#[derive(Debug)]
struct Replay(Arc<rustls::sign::CertifiedKey>);

impl rustls::server::ResolvesServerCert for Replay {
    fn resolve(&self, _hello: rustls::server::ClientHello<'_>) -> Option<Arc<rustls::sign::CertifiedKey>> {
        Some(self.0.clone())
    }
}

async fn replay_server(cert: rustls::pki_types::CertificateDer<'static>) -> (u16, Arc<AtomicUsize>) {
    let own_key = rcgen::KeyPair::generate().unwrap();
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let signer = provider
        .key_provider
        .load_private_key(rustls::pki_types::PrivateKeyDer::Pkcs8(own_key.serialize_der().into()))
        .unwrap();
    let certified = Arc::new(rustls::sign::CertifiedKey::new(vec![cert], signer));
    let cfg = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_cert_resolver(Arc::new(Replay(certified)));
    serve_tls(cfg, Mode::Http).await
}

/// A port nothing listens on.
async fn dead_port() -> u16 {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    l.local_addr().unwrap().port()
}

/// GET / through the relay; `None` if the relay closed the connection without an answer.
async fn get(relay: SocketAddr) -> Option<String> {
    let mut s = TcpStream::connect(relay).await.unwrap();
    s.write_all(b"GET / HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n").await.ok()?;
    let mut buf = Vec::new();
    tokio::time::timeout(Duration::from_secs(20), s.read_to_end(&mut buf)).await.unwrap().ok()?;
    let text = String::from_utf8(buf).ok()?;
    if text.is_empty() {
        return None;
    }
    Some(text.split("\r\n\r\n").nth(1).unwrap_or("").to_string())
}

fn cfg(port: u16, fp: Fingerprint, id: Option<&str>) -> RelayConfig {
    let mut c = RelayConfig::new("127.0.0.1", port, fp, id.map(str::to_string));
    c.connect_timeout = Duration::from_secs(2);
    c.browse_timeout = Duration::from_secs(2);
    c
}

struct Fake(Vec<Candidate>);

impl Discover for Fake {
    fn browse(&self, _timeout: Duration, tx: mpsc::UnboundedSender<Candidate>) -> BoxFuture {
        let list = self.0.clone();
        Box::pin(async move {
            for c in list {
                let _ = tx.send(c);
            }
        })
    }
}

fn cand(id: &str, port: u16) -> Candidate {
    Candidate { id: Some(id.into()), addrs: vec![IpAddr::V4(Ipv4Addr::LOCALHOST)], tls_port: port }
}

fn recorder() -> (Arc<Mutex<Vec<Moved>>>, tessel_relay::relay::OnMoved) {
    let moved = Arc::new(Mutex::new(Vec::new()));
    let m = moved.clone();
    (moved, Arc::new(move |x| m.lock().unwrap().push(x)))
}

#[tokio::test]
async fn right_key_is_relayed() {
    let s = server(Mode::Http).await;
    let relay = Relay::start(cfg(s.port, s.fp, Some("pc")), None, None).await.unwrap();
    assert!(relay.base_url().starts_with("http://127.0.0.1:"));
    assert_eq!(get(relay.local_addr()).await.as_deref(), Some(format!("hello from {}", s.port).as_str()));
    // Twice: each webview connection gets its own pinned TLS connection.
    assert_eq!(get(relay.local_addr()).await.as_deref(), Some(format!("hello from {}", s.port).as_str()));
    assert_eq!(s.handshakes.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn wrong_key_is_rejected() {
    let s = server(Mode::Http).await;
    let other = server(Mode::Http).await;
    // Directly: the handshake fails as WrongKey.
    let err = connect_pinned(&connector(other.fp), "127.0.0.1", s.port, Duration::from_secs(2)).await.err().unwrap();
    assert!(matches!(err, ConnectError::WrongKey), "{err}");
    // Through the relay: the webview's connection closes with nothing relayed.
    let relay = Relay::start(cfg(s.port, other.fp, Some("pc")), None, None).await.unwrap();
    assert_eq!(get(relay.local_addr()).await, None);
    assert_eq!(s.handshakes.load(Ordering::SeqCst), 0, "server saw a completed handshake");
}

#[tokio::test]
async fn pinned_cert_without_its_private_key_is_rejected() {
    let real = server(Mode::Http).await;
    let (port, handshakes) = replay_server(real.cert.clone()).await;
    // The certificate's key hash matches the pin, but the handshake signature can't verify.
    let r = connect_pinned(&connector(real.fp), "127.0.0.1", port, Duration::from_secs(2)).await;
    assert!(r.is_err(), "a server without the private key was trusted");
    let relay = Relay::start(cfg(port, real.fp, Some("pc")), None, None).await.unwrap();
    assert_eq!(get(relay.local_addr()).await, None);
    assert_eq!(handshakes.load(Ordering::SeqCst), 0, "replaying server completed a handshake");
}

#[tokio::test]
async fn websocket_passes_through() {
    let s = server(Mode::Ws).await;
    let relay = Relay::start(cfg(s.port, s.fp, Some("pc")), None, None).await.unwrap();
    let tcp = TcpStream::connect(relay.local_addr()).await.unwrap();
    let url = format!("ws://{}/ws?token=abc", relay.local_addr());
    let (mut ws, resp) = tokio_tungstenite::client_async(url, tcp).await.unwrap();
    assert_eq!(resp.status(), 101);
    ws.send(Message::text("ping")).await.unwrap();
    let echoed = tokio::time::timeout(Duration::from_secs(5), ws.next()).await.unwrap().unwrap().unwrap();
    assert_eq!(echoed, Message::text("ping"));
    ws.send(Message::binary(vec![1u8, 2, 3])).await.unwrap();
    let echoed = tokio::time::timeout(Duration::from_secs(5), ws.next()).await.unwrap().unwrap().unwrap();
    assert_eq!(echoed, Message::binary(vec![1u8, 2, 3]));
}

#[tokio::test]
async fn refind_ignores_wrong_id_and_wrong_key() {
    let real = server(Mode::Http).await;
    let impostor = server(Mode::Http).await; // right id, other key
    let lookalike = server(Mode::Http).await; // other id (its key is irrelevant: never contacted)
    let stored = dead_port().await;
    let fake = Fake(vec![cand("other-pc", lookalike.port), cand("pc", impostor.port), cand("pc", real.port)]);
    let (moved, on_moved) = recorder();
    let relay = Relay::start(cfg(stored, real.fp, Some("pc")), Some(Arc::new(fake)), Some(on_moved)).await.unwrap();

    assert_eq!(get(relay.local_addr()).await.as_deref(), Some(format!("hello from {}", real.port).as_str()));
    assert_eq!(relay.target(), ("127.0.0.1".to_string(), real.port));
    assert_eq!(*moved.lock().unwrap(), vec![Moved { host: "127.0.0.1".into(), port: real.port }]);
    assert_eq!(lookalike.handshakes.load(Ordering::SeqCst), 0, "a host with another id was contacted");
    assert_eq!(impostor.handshakes.load(Ordering::SeqCst), 0, "the impostor completed a handshake");
    // Later connections go straight to the new address.
    assert_eq!(get(relay.local_addr()).await.as_deref(), Some(format!("hello from {}", real.port).as_str()));
    assert_eq!(moved.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn refind_with_only_untrusted_candidates_keeps_address() {
    let real = server(Mode::Http).await;
    let impostor = server(Mode::Http).await;
    let stored = dead_port().await;
    // Same id, wrong key; right key... under another id.
    let fake = Fake(vec![cand("pc", impostor.port), cand("other-pc", real.port)]);
    let (moved, on_moved) = recorder();
    let relay = Relay::start(cfg(stored, real.fp, Some("pc")), Some(Arc::new(fake)), Some(on_moved)).await.unwrap();
    assert_eq!(get(relay.local_addr()).await, None);
    assert_eq!(relay.target(), ("127.0.0.1".to_string(), stored));
    assert!(moved.lock().unwrap().is_empty());
    assert_eq!(real.handshakes.load(Ordering::SeqCst) + impostor.handshakes.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn stored_address_answering_with_another_key_triggers_refind() {
    let real = server(Mode::Http).await;
    let squatter = server(Mode::Http).await; // took the PC's old address
    let fake = Fake(vec![cand("pc", real.port)]);
    let (moved, on_moved) = recorder();
    let relay = Relay::start(cfg(squatter.port, real.fp, Some("pc")), Some(Arc::new(fake)), Some(on_moved)).await.unwrap();
    assert_eq!(get(relay.local_addr()).await.as_deref(), Some(format!("hello from {}", real.port).as_str()));
    assert_eq!(squatter.handshakes.load(Ordering::SeqCst), 0);
    assert_eq!(moved.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn stopping_closes_the_listener() {
    let s = server(Mode::Http).await;
    let relay = Relay::start(cfg(s.port, s.fp, None), None, None).await.unwrap();
    let addr = relay.local_addr();
    relay.stop();
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(TcpStream::connect(addr).await.is_err(), "relay still listening after stop");
}
