//! ZenCode 移动保活插件：dataSync 前台服务降低后台被冻结/断网概率，
//! 外加屏幕常亮 flag。仅移动端（桌面 target 下本 crate 为空）。
//! 真正的恢复仍由官方页面 replayable 语义完成，本插件不承载业务状态。
#![cfg(mobile)]

use tauri::{
    plugin::{Builder, TauriPlugin},
    Runtime,
};

#[cfg(target_os = "android")]
const PLUGIN_IDENTIFIER: &str = "dev.zencode.mobile.keepalive";

/// 初始化保活插件。iOS 前台保活机制不同（无前台服务概念），属 M5 真机阶段。
pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("mobile-keepalive")
        .setup(|_app, api| {
            #[cfg(target_os = "android")]
            api.register_android_plugin(PLUGIN_IDENTIFIER, "KeepAlivePlugin")?;
            Ok(())
        })
        .build()
}
