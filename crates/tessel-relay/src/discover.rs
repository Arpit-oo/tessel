//! Finding the paired PC again on the LAN: `_tessel._tcp` mDNS browse. Behind a trait so the
//! relay's choice of candidate (id and key must both match) is testable without a network.
use std::future::Future;
use std::net::IpAddr;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;

pub const SERVICE_TYPE: &str = "_tessel._tcp.local.";

/// One advertised Tessel host. Its claims (`id`, addresses) are untrusted until a pinned TLS
/// handshake to it succeeds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    /// TXT `id`: the host's stable instance id.
    pub id: Option<String>,
    pub addrs: Vec<IpAddr>,
    /// TXT `tls`: the TLS port. Hosts without it (older versions) can't be candidates.
    pub tls_port: u16,
}

pub type BoxFuture = Pin<Box<dyn Future<Output = ()> + Send>>;

pub trait Discover: Send + Sync + 'static {
    /// Send candidates on `tx` as they are found, for up to `timeout` or until `tx` is closed.
    fn browse(&self, timeout: Duration, tx: mpsc::UnboundedSender<Candidate>) -> BoxFuture;
}

/// Called with `true` before a browse and `false` after it (Android: hold a Wi-Fi MulticastLock
/// meanwhile, or the radio drops multicast replies). Runs on a blocking thread.
pub type BrowseHook = Arc<dyn Fn(bool) + Send + Sync>;

/// Real mDNS browse (mdns-sd).
#[derive(Default, Clone)]
pub struct MdnsDiscover {
    pub hook: Option<BrowseHook>,
}

impl Discover for MdnsDiscover {
    fn browse(&self, timeout: Duration, tx: mpsc::UnboundedSender<Candidate>) -> BoxFuture {
        let hook = self.hook.clone();
        Box::pin(async move {
            if let Some(h) = hook.clone() {
                let _ = tokio::task::spawn_blocking(move || h(true)).await;
            }
            browse_mdns(timeout, &tx).await;
            if let Some(h) = hook {
                let _ = tokio::task::spawn_blocking(move || h(false)).await;
            }
        })
    }
}

async fn browse_mdns(timeout: Duration, tx: &mpsc::UnboundedSender<Candidate>) {
    use mdns_sd::{ServiceDaemon, ServiceEvent};
    let daemon = match ServiceDaemon::new() {
        Ok(d) => d,
        Err(e) => {
            log::warn!("mDNS unavailable: {e}");
            return;
        }
    };
    let rx = match daemon.browse(SERVICE_TYPE) {
        Ok(rx) => rx,
        Err(e) => {
            log::warn!("mDNS browse failed: {e}");
            let _ = daemon.shutdown();
            return;
        }
    };
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        let ev = tokio::select! {
            ev = rx.recv_async() => ev,
            _ = tokio::time::sleep_until(deadline) => break,
            _ = tx.closed() => break,
        };
        let Ok(ev) = ev else { break };
        if let ServiceEvent::ServiceResolved(info) = ev {
            let Some(tls_port) = info.get_property_val_str("tls").and_then(|p| p.parse::<u16>().ok()) else {
                continue;
            };
            let mut addrs: Vec<IpAddr> = info.get_addresses_v4().into_iter().map(IpAddr::V4).collect();
            addrs.sort();
            let c = Candidate { id: info.get_property_val_str("id").map(str::to_string), addrs, tls_port };
            if tx.send(c).is_err() {
                break;
            }
        }
    }
    let _ = daemon.stop_browse(SERVICE_TYPE);
    let _ = daemon.shutdown();
}
