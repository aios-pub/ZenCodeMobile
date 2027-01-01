//! 插件构建：命令权限自动生成 + android/ 工程挂接。
const COMMANDS: &[&str] = &["scan", "request_camera_permission"];

fn main() {
    tauri_plugin::Builder::new(COMMANDS)
        .android_path("android")
        .try_build()
        .unwrap();
}
