//! Tessel Android app: a Tauri shell around the shared Svelte deck client (`client/dist`), plus
//! the pinned-TLS relay to the PC (`relay`).
mod relay;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[allow(unused_mut)]
    let mut builder = tauri::Builder::default()
        .manage(relay::RelayState::default())
        .invoke_handler(tauri::generate_handler![relay::relay_start, relay::relay_stop]);
    #[cfg(mobile)]
    {
        builder = builder
            .plugin(tauri_plugin_haptics::init())
            .plugin(tauri_plugin_barcode_scanner::init())
            .plugin(tauri_plugin_tessel_notify::init());
    }
    builder
        .run(tauri::generate_context!())
        .expect("error while running Tessel");
}
