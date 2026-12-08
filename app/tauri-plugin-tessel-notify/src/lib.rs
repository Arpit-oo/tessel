//! Tessel notify: on Android, a foreground service keeps a notify-role WebSocket to the host
//! (`/ws?role=notify`) and turns Claude Code permission requests into heads-up notifications with
//! Allow / Deny, so they can be answered while the tablet is locked or the app is in the
//! background. Commands are implemented in Kotlin (`android/`) and invoked straight from JS
//! (`plugin:tessel-notify|start`, `stop`, `request_permissions`, `check_permissions`,
//! `take_open_request`). Other platforms: no-op (the plugin is only registered on mobile).
use tauri::{
    plugin::{Builder, TauriPlugin},
    Runtime,
};

#[cfg(target_os = "android")]
const PLUGIN_IDENTIFIER: &str = "dev.tessel.notify";

pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("tessel-notify")
        .setup(|_app, _api| {
            #[cfg(target_os = "android")]
            _api.register_android_plugin(PLUGIN_IDENTIFIER, "NotifyPlugin")?;
            Ok(())
        })
        .build()
}
