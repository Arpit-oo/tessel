//! The loopback relay: the app's webview talks plain HTTP/WebSocket to `127.0.0.1:<port>`, and
//! every connection is piped byte for byte to the host over TLS that trusts only the pinned key.
//! Being a byte pipe, it needs no HTTP knowledge: requests, responses and WebSocket upgrades pass
//! through unchanged (the host's token checks still apply).
//!
//! When the stored address fails (nothing answers, or a different key answers), the relay browses
//! mDNS for the paired host's instance id, connects to each matching candidate with the same pin,
//! and moves to the first that proves the key. A candidate with the right id but another key is
//! never used, and nothing ever falls back to plain HTTP.
use crate::discover::{Candidate, Discover};
use crate::pin::{connect_pinned, connector, ConnectError, Fingerprint};
use std::collections::HashSet;
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, watch};
use tokio_rustls::client::TlsStream;
use tokio_rustls::TlsConnector;

/// After a re-find found nothing, connections fail fast for this long instead of browsing again.
const REFIND_COOLDOWN: Duration = Duration::from_secs(3);

#[derive(Clone)]
pub struct RelayConfig {
    /// Stored host address (an IP from the pair QR, or from an earlier re-find).
    pub host: String,
    /// Host TLS port.
    pub port: u16,
    pub pin: Fingerprint,
    /// Host instance id; mDNS candidates must announce it. `None` (a pairing whose id was
    /// missing or malformed): the re-find relies on the key alone. That is still safe, because
    /// only a host holding the pinned private key completes the handshake, but it may try more
    /// candidates.
    pub id: Option<String>,
    pub connect_timeout: Duration,
    pub browse_timeout: Duration,
}

impl RelayConfig {
    pub fn new(host: impl Into<String>, port: u16, pin: Fingerprint, id: Option<String>) -> Self {
        Self { host: host.into(), port, pin, id, connect_timeout: Duration::from_secs(3), browse_timeout: Duration::from_secs(4) }
    }
}

/// The host was found at a new address (already in use by the relay).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Moved {
    pub host: String,
    pub port: u16,
}

pub type OnMoved = Arc<dyn Fn(Moved) + Send + Sync>;

struct Shared {
    pin: Fingerprint,
    id: Option<String>,
    tls: TlsConnector,
    target: Mutex<(String, u16)>,
    discover: Option<Arc<dyn Discover>>,
    on_moved: Option<OnMoved>,
    /// Serializes re-finds; holds when the last one failed.
    refind: tokio::sync::Mutex<Option<Instant>>,
    connect_timeout: Duration,
    browse_timeout: Duration,
}

/// A running relay. Dropping it (or [`Relay::stop`]) closes the listener and every open pipe.
pub struct Relay {
    local: SocketAddr,
    shared: Arc<Shared>,
    stop: watch::Sender<bool>,
}

impl Drop for Relay {
    fn drop(&mut self) {
        let _ = self.stop.send(true);
    }
}

impl Relay {
    /// Bind `127.0.0.1:<random>` and start relaying (on the current tokio runtime).
    pub async fn start(cfg: RelayConfig, discover: Option<Arc<dyn Discover>>, on_moved: Option<OnMoved>) -> io::Result<Relay> {
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).await?;
        let local = listener.local_addr()?;
        let shared = Arc::new(Shared {
            pin: cfg.pin,
            id: cfg.id,
            tls: connector(cfg.pin),
            target: Mutex::new((cfg.host, cfg.port)),
            discover,
            on_moved,
            refind: tokio::sync::Mutex::new(None),
            connect_timeout: cfg.connect_timeout,
            browse_timeout: cfg.browse_timeout,
        });
        let (stop, stop_rx) = watch::channel(false);
        tokio::spawn(accept_loop(listener, shared.clone(), stop_rx));
        Ok(Relay { local, shared, stop })
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.local
    }

    /// `http://127.0.0.1:<port>`: the base URL the webview uses instead of the host's.
    pub fn base_url(&self) -> String {
        format!("http://{}", self.local)
    }

    /// Where the host is now believed to be.
    pub fn target(&self) -> (String, u16) {
        self.shared.target()
    }

    pub fn pin(&self) -> Fingerprint {
        self.shared.pin
    }

    pub fn id(&self) -> Option<&str> {
        self.shared.id.as_deref()
    }

    pub fn stop(self) {}
}

async fn accept_loop(listener: TcpListener, sh: Arc<Shared>, mut stop: watch::Receiver<bool>) {
    loop {
        let accepted = tokio::select! {
            a = listener.accept() => a,
            _ = stop.wait_for(|s| *s) => return,
        };
        match accepted {
            Ok((client, peer)) if peer.ip().is_loopback() => {
                let (sh, stop) = (sh.clone(), stop.clone());
                tokio::spawn(pipe(sh, client, stop));
            }
            Ok(_) => {}
            Err(e) => {
                log::warn!("relay accept failed: {e}");
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }
    }
}

async fn pipe(sh: Arc<Shared>, mut client: TcpStream, mut stop: watch::Receiver<bool>) {
    let _ = client.set_nodelay(true);
    let upstream = tokio::select! {
        u = sh.upstream() => u,
        _ = stop.wait_for(|s| *s) => return,
    };
    let Some(mut up) = upstream else { return }; // dropping `client` = a network error in the webview
    tokio::select! {
        _ = tokio::io::copy_bidirectional(&mut client, &mut up) => {}
        _ = stop.wait_for(|s| *s) => {}
    }
}

impl Shared {
    fn target(&self) -> (String, u16) {
        self.target.lock().unwrap().clone()
    }

    async fn connect(&self, host: &str, port: u16) -> Result<TlsStream<TcpStream>, ConnectError> {
        connect_pinned(&self.tls, host, port, self.connect_timeout).await
    }

    /// A pinned TLS stream to the host: the stored address, else a re-find.
    async fn upstream(&self) -> Option<TlsStream<TcpStream>> {
        let (host, port) = self.target();
        match self.connect(&host, port).await {
            Ok(s) => return Some(s),
            Err(ConnectError::WrongKey) => log::warn!("relay: {host}:{port} answered with another key; not trusted"),
            Err(e) => log::info!("relay: {host}:{port} {e}"),
        }
        self.refind((host, port)).await
    }

    async fn refind(&self, failed: (String, u16)) -> Option<TlsStream<TcpStream>> {
        let discover = self.discover.clone()?;
        let mut last_fail = self.refind.lock().await;
        // Another connection may have moved the target while this one waited.
        let now = self.target();
        if now != failed {
            if let Ok(s) = self.connect(&now.0, now.1).await {
                return Some(s);
            }
        }
        if last_fail.is_some_and(|t| t.elapsed() < REFIND_COOLDOWN) {
            return None;
        }
        match self.browse(discover).await {
            Some((ip, port, s)) => {
                *last_fail = None;
                let host = ip.to_string();
                *self.target.lock().unwrap() = (host.clone(), port);
                log::info!("relay: host found again at {host}:{port}");
                if let Some(cb) = &self.on_moved {
                    cb(Moved { host, port });
                }
                Some(s)
            }
            None => {
                *last_fail = Some(Instant::now());
                None
            }
        }
    }

    /// First candidate that announces our id and proves our key.
    async fn browse(&self, discover: Arc<dyn Discover>) -> Option<(IpAddr, u16, TlsStream<TcpStream>)> {
        let (tx, mut rx) = mpsc::unbounded_channel::<Candidate>();
        let task = tokio::spawn(discover.browse(self.browse_timeout, tx));
        let mut tried = HashSet::new();
        let search = async {
            while let Some(c) = rx.recv().await {
                if let Some(want) = &self.id {
                    if c.id.as_deref() != Some(want.as_str()) {
                        continue; // another Tessel host on the network
                    }
                }
                for ip in c.addrs {
                    if !tried.insert((ip, c.tls_port)) {
                        continue;
                    }
                    match self.connect(&ip.to_string(), c.tls_port).await {
                        Ok(s) => return Some((ip, c.tls_port, s)),
                        Err(ConnectError::WrongKey) => {
                            log::warn!("relay: {ip}:{} claims our host id with another key; ignored", c.tls_port)
                        }
                        Err(e) => log::info!("relay: candidate {ip}:{} {e}", c.tls_port),
                    }
                }
            }
            None
        };
        let budget = self.browse_timeout + self.connect_timeout * 2;
        let found = tokio::time::timeout(budget, search).await.ok().flatten();
        // Closing the channel ends the browse through its normal exit (mDNS daemon stopped,
        // MulticastLock released). Abort only as a last resort; its guard still cleans up.
        drop(rx);
        let mut task = task;
        if tokio::time::timeout(Duration::from_secs(1), &mut task).await.is_err() {
            task.abort();
        }
        found
    }
}
