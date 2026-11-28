// Commands the webview may call directly as `plugin:harbor-android|<name>`.
// Rust reaches the same Kotlin methods through `HarborAndroid` without them.
const COMMANDS: &[&str] = &[];

fn main() {
    tauri_plugin::Builder::new(COMMANDS)
        .android_path("android")
        .build();
}
