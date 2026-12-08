const COMMANDS: &[&str] = &["start", "stop", "request_permissions", "check_permissions", "take_open_request"];

fn main() {
    tauri_plugin::Builder::new(COMMANDS).android_path("android").build();
}
