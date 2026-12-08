//! M2c: Tauri commands around the pinned-TLS relay (`tessel-relay`). JS calls `relay_start` with
//! the PC's address, TLS port, key fingerprint and instance id from pairing, and then sends every
//! request to the returned `http://127.0.0.1:<port>` base. When the relay finds the PC at a new
//! address by mDNS it emits `relay-moved` `{host, port}` so JS can store it and re-point the
//! notify service.
use std::sync::Arc;
use tauri::{async_runtime::Mutex, AppHandle, Emitter, Runtime, State};
use tessel_relay::{Fingerprint, MdnsDiscover, Moved, Relay, RelayConfig};

#[derive(Default)]
pub struct RelayState(Mutex<Option<Running>>);

struct Running {
    relay: Relay,
    /// What JS asked for (the relay's own target may have moved since).
    asked: (String, u16),
}

#[derive(serde::Serialize)]
pub struct Started {
    base: String,
}

#[derive(Clone, serde::Serialize)]
struct MovedEvent {
    host: String,
    port: u16,
}

fn valid_host(h: &str) -> bool {
    !h.is_empty() && h.len() <= 253 && h.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':'))
}

/// Start the relay (or keep the running one if nothing changed). Errors leave no relay running.
#[tauri::command]
pub async fn relay_start<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, RelayState>,
    host: String,
    port: u16,
    fp: String,
    id: Option<String>,
) -> Result<Started, String> {
    let pin = Fingerprint::from_b64url(&fp).ok_or("bad key fingerprint")?;
    if !valid_host(&host) || port == 0 {
        return Err("bad host address".into());
    }
    let mut g = state.0.lock().await;
    if let Some(r) = g.as_ref() {
        let same_pc = r.relay.pin() == pin && r.relay.id() == id.as_deref();
        if same_pc && (r.asked == (host.clone(), port) || r.relay.target() == (host.clone(), port)) {
            return Ok(Started { base: r.relay.base_url() });
        }
    }
    g.take(); // stop the old relay and its open pipes first
    let emitter = app.clone();
    let on_moved: tessel_relay::relay::OnMoved = Arc::new(move |m: Moved| {
        let _ = emitter.emit("relay-moved", MovedEvent { host: m.host, port: m.port });
    });
    let discover = MdnsDiscover { hook: multicast_hook(&app) };
    let relay = Relay::start(RelayConfig::new(host.clone(), port, pin, id), Some(Arc::new(discover)), Some(on_moved))
        .await
        .map_err(|e| format!("relay: {e}"))?;
    let base = relay.base_url();
    *g = Some(Running { relay, asked: (host, port) });
    Ok(Started { base })
}

#[tauri::command]
pub async fn relay_stop(state: State<'_, RelayState>) -> Result<(), String> {
    state.0.lock().await.take();
    Ok(())
}

/// Android drops multicast replies unless a Wi-Fi MulticastLock is held: hold one (through the
/// notify plugin's Kotlin side) only while an mDNS browse runs.
#[cfg(target_os = "android")]
fn multicast_hook<R: Runtime>(app: &AppHandle<R>) -> Option<tessel_relay::discover::BrowseHook> {
    let app = app.clone();
    Some(Arc::new(move |on| tauri_plugin_tessel_notify::multicast(&app, on)))
}

#[cfg(not(target_os = "android"))]
fn multicast_hook<R: Runtime>(_app: &AppHandle<R>) -> Option<tessel_relay::discover::BrowseHook> {
    None
}
