const COMMANDS: &[&str] = &["start", "stop", "request_permissions", "check_permissions", "take_open_request", "multicast"];

fn main() {
    tauri_plugin::Builder::new(COMMANDS).android_path("android").build();
}
