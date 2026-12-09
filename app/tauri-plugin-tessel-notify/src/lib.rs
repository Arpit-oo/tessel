//! Tessel notify: on Android, a foreground service keeps a notify-role WebSocket to the host
//! (`/ws?role=notify`) and turns Claude Code permission requests into heads-up notifications with
//! Allow / Deny, so they can be answered while the tablet is locked or the app is in the
//! background. Commands are implemented in Kotlin (`android/`) and invoked straight from JS
//! (`plugin:tessel-notify|start`, `stop`, `request_permissions`, `check_permissions`,
//! `take_open_request`). Other platforms: no-op (the plugin is only registered on mobile).
//!
//! Rust side only: [`multicast`] holds or releases a Wi-Fi MulticastLock (the app's relay needs
//! one while it browses mDNS for the PC; Android drops multicast replies without it).
use tauri::{
    plugin::{Builder, TauriPlugin},
    AppHandle, Runtime,
};

#[cfg(target_os = "android")]
const PLUGIN_IDENTIFIER: &str = "dev.tessel.notify";

#[cfg(target_os = "android")]
struct Handle<R: Runtime>(tauri::plugin::PluginHandle<R>);

pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("tessel-notify")
        .setup(|_app, _api| {
            #[cfg(target_os = "android")]
            {
                use tauri::Manager;
                let h = _api.register_android_plugin(PLUGIN_IDENTIFIER, "NotifyPlugin")?;
                _app.manage(Handle(h));
            }
            Ok(())
        })
        .build()
}

/// Hold (`true`) or release (`false`) the app's Wi-Fi MulticastLock. Blocking; best effort (a
/// failure only means the mDNS browse may hear nothing). No-op off Android.
pub fn multicast<R: Runtime>(_app: &AppHandle<R>, _on: bool) {
    #[cfg(target_os = "android")]
    {
        use tauri::Manager;
        if let Some(h) = _app.try_state::<Handle<R>>() {
            if let Err(e) = h.0.run_mobile_plugin::<serde_json::Value>("multicast", serde_json::json!({ "on": _on })) {
                eprintln!("tessel-notify: multicast lock: {e}");
            }
        }
    }
}
