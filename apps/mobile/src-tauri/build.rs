//! 应用构建：为 app 内定义的命令生成权限（InlinedPlugin），
//! 使 remote-vault-bridge capability 能把 vault_capture 授给远控页（远端 origin）。

fn main() {
    let attributes = tauri_build::Attributes::new()
        .app_manifest(tauri_build::AppManifest::new().commands(&[
        "vault_capture",
        "vault_list",
        "vault_remove",
        "connect_account",
        "add_account",
        "connect_device",
        "overview_fetch",
        "plan_scan_target",
    ]));
    tauri_build::try_build(attributes).unwrap();
}
