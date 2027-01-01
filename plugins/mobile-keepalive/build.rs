//! 插件构建：注册命令名（自动生成权限）并把 android/ 工程挂给 tauri CLI。
const COMMANDS: &[&str] = &["keepalive_start", "keepalive_stop", "request_notification_permission"];

fn main() {
    tauri_plugin::Builder::new(COMMANDS)
        .android_path("android")
        .try_build()
        .unwrap();
}
