const COMMANDS: &[&str] = &["start", "stop", "request_permissions", "check_permissions", "take_open_request", "multicast", "bt_permission", "bt_devices", "bt_start", "bt_stop", "bt_status"];

fn main() {
    tauri_plugin::Builder::new(COMMANDS).android_path("android").build();
}
