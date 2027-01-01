//! 插件构建：无 JS 可见命令（Rust 经 run_mobile_plugin 直调 Kotlin，不经 ACL，R8）。
const COMMANDS: &[&str] = &[];

fn main() {
    tauri_plugin::Builder::new(COMMANDS)
        .android_path("android")
        .try_build()
        .unwrap();
}
