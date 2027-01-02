//! 应用构建：为 app 内定义的命令生成权限（InlinedPlugin），
//! 使 remote-vault-bridge capability 能把 vault_capture 授给远控页（远端 origin）。

fn main() {
    let attributes = tauri_build::Attributes::new()
        .app_manifest(tauri_build::AppManifest::new().commands(&[
        // 真机踩坑（2027-01-01）：resolve_remote_url 只加了 invoke_handler 与前端调用，
        // 漏了本清单与 capability，设备上报 "Command resolve_remote_url not allowed by ACL"。
        // AGENTS.md ACL 三件套：invoke_handler 注册、本处 AppManifest::commands、
        // capabilities/default.json 的 allow-<命令> 三处必须同时在位。
        "resolve_remote_url",
        "vault_capture",
        "vault_list",
        "vault_remove",
        "connect_account",
        "add_account",
        "connect_device",
        "overview_fetch",
        "plan_scan_target",
        "check_update",
    ]));
    tauri_build::try_build(attributes).unwrap();
}
