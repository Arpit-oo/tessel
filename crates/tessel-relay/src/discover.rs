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

/// Undoes a browse on every exit path, including the future being dropped or aborted mid-way:
/// stops the mDNS daemon and releases the hook (MulticastLock). The release runs on its own
/// thread (Drop can't await) after any acquire still in flight has finished, so a release can
/// never overtake its acquire and leave the lock held.
#[derive(Default)]
struct BrowseGuard {
    hook: Option<BrowseHook>,
    acquiring: Option<std::thread::JoinHandle<()>>,
    daemon: Option<mdns_sd::ServiceDaemon>,
}

impl Drop for BrowseGuard {
    fn drop(&mut self) {
        if let Some(d) = self.daemon.take() {
            let _ = d.stop_browse(SERVICE_TYPE);
            let _ = d.shutdown();
        }
        if let Some(h) = self.hook.take() {
            let acquiring = self.acquiring.take();
            std::thread::spawn(move || {
                if let Some(j) = acquiring {
                    let _ = j.join();
                }
                h(false);
            });
        }
    }
}

impl Discover for MdnsDiscover {
    fn browse(&self, timeout: Duration, tx: mpsc::UnboundedSender<Candidate>) -> BoxFuture {
        let hook = self.hook.clone();
        Box::pin(async move {
            let mut guard = BrowseGuard::default();
            if let Some(h) = hook {
                let (done_tx, done_rx) = tokio::sync::oneshot::channel::<()>();
                let acquire = h.clone();
                // The guard owns the release from here on, even if this future is dropped while
                // the acquire is still running.
                guard.acquiring = Some(std::thread::spawn(move || {
                    acquire(true);
                    let _ = done_tx.send(());
                }));
                guard.hook = Some(h);
                let _ = done_rx.await;
            }
            browse_mdns(timeout, &tx, &mut guard).await;
            drop(guard);
        })
    }
}

async fn browse_mdns(timeout: Duration, tx: &mpsc::UnboundedSender<Candidate>, guard: &mut BrowseGuard) {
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
            guard.daemon = Some(daemon);
            return;
        }
    };
    guard.daemon = Some(daemon);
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
    // The guard stops the daemon.
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    fn recording() -> (Arc<Mutex<Vec<bool>>>, BrowseHook) {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let c = calls.clone();
        (calls, Arc::new(move |on| c.lock().unwrap().push(on)))
    }

    async fn settle(calls: &Mutex<Vec<bool>>) -> Vec<bool> {
        for _ in 0..100 {
            if calls.lock().unwrap().len() >= 2 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        calls.lock().unwrap().clone()
    }

    /// The relay drops the browse as soon as a candidate proves the key: the lock must still be
    /// released (it used to stay held until a later re-find failed).
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn aborted_browse_releases_the_hook() {
        let (calls, hook) = recording();
        let d = MdnsDiscover { hook: Some(hook) };
        let (tx, _rx) = mpsc::unbounded_channel();
        let task = tokio::spawn(d.browse(Duration::from_secs(30), tx));
        tokio::time::sleep(Duration::from_millis(300)).await;
        task.abort();
        let _ = task.await;
        assert_eq!(settle(&calls).await, vec![true, false]);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn closed_channel_ends_browse_and_releases_the_hook() {
        let (calls, hook) = recording();
        let d = MdnsDiscover { hook: Some(hook) };
        let (tx, rx) = mpsc::unbounded_channel();
        let task = tokio::spawn(d.browse(Duration::from_secs(30), tx));
        tokio::time::sleep(Duration::from_millis(300)).await;
        drop(rx);
        tokio::time::timeout(Duration::from_secs(5), task).await.expect("browse kept running").unwrap();
        assert_eq!(settle(&calls).await, vec![true, false]);
    }
}
