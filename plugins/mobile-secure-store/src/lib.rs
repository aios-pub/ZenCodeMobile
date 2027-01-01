//! ZenCode 保险箱静态加密门面：AndroidKeyStore AES-256-GCM（密钥不可导出）。
//! Rust 保险箱经 run_mobile_plugin 直调 Kotlin（不经 JS/ACL——R8：凭据不经过前端）。
//! 仅移动端（桌面 target 下本 crate 为空，保险箱回落明文文件）。
#![cfg(mobile)]

use serde::{Deserialize, Serialize};
use tauri::plugin::{Builder, PluginHandle};
use tauri::Runtime;

#[cfg(target_os = "android")]
const PLUGIN_IDENTIFIER: &str = "dev.zencode.mobile.securestore";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FileArgs<'a> {
    name: &'a str,
    content: &'a str,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReadResponse {
    #[serde(default)]
    content: Option<String>,
}

/// AndroidKeyStore 加密文件的读写门面（vault.json 密文落盘）。
pub struct SecureStore<R: Runtime> {
    plugin_handle: PluginHandle<R>,
}

impl<R: Runtime> SecureStore<R> {
    /// 读密文文件并解密；文件不存在返回 None（调用方走明文 legacy 迁移）。
    pub fn read(&self, name: &str) -> Result<Option<String>, tauri::Error> {
        Ok(self
            .plugin_handle
            .run_mobile_plugin::<ReadResponse>("secureRead", FileArgs { name, content: "" })?
            .content)
    }

    /// 加密并写密文文件。
    pub fn write(&self, name: &str, content: &str) -> Result<(), tauri::Error> {
        self.plugin_handle
            .run_mobile_plugin::<()>("secureWrite", FileArgs { name, content })?;
        Ok(())
    }
}

pub fn init<R: Runtime>() -> tauri::TauriPlugin<R> {
    Builder::new("mobile-secure-store")
        .setup(|_app, api| {
            #[cfg(target_os = "android")]
            {
                let handle =
                    api.register_android_plugin(PLUGIN_IDENTIFIER, "SecureStorePlugin")?;
                _app.manage(SecureStore {
                    plugin_handle: handle,
                });
            }
            Ok(())
        })
        .build()
}
