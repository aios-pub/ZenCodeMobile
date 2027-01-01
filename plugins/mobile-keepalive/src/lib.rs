//! ZenCode 移动保活插件：dataSync 前台服务降低后台被冻结/断网概率，
//! 外加屏幕常亮 flag。仅移动端（桌面 target 下本 crate 为空）。
//! 真正的恢复仍由官方页面 replayable 语义完成，本插件不承载业务状态。
#![cfg(mobile)]

use tauri::plugin::{Builder, PluginHandle, TauriPlugin};
use tauri::{Manager, Runtime};

#[cfg(target_os = "android")]
const PLUGIN_IDENTIFIER: &str = "dev.zencode.mobile.keepalive";

/// 插件句柄：供壳侧在回到启动页时停保活（06：启动页无保活通知）。
pub struct KeepAliveHandle<R: Runtime> {
    plugin_handle: PluginHandle<R>,
}

impl<R: Runtime> KeepAliveHandle<R> {
    /// run_mobile_plugin 的错误类型是 PluginInvokeError（非 tauri::Error），统一映射为 String。
    pub fn stop(&self) -> Result<(), String> {
        self.plugin_handle
            .run_mobile_plugin::<()>("keepaliveStop", ())
            .map_err(|e| e.to_string())
    }
}

/// 停保活：无句柄（未初始化 / iOS 未实现）时为无操作。
pub fn stop<R: Runtime, M: Manager<R>>(manager: &M) -> Result<(), String> {
    if let Some(state) = manager.try_state::<KeepAliveHandle<R>>() {
        state.stop()
    } else {
        Ok(())
    }
}

/// 初始化保活插件。iOS 前台保活机制不同（无前台服务概念），属 M5 真机阶段。
pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("mobile-keepalive")
        .setup(|_app, api| {
            #[cfg(target_os = "android")]
            {
                let handle = api.register_android_plugin(PLUGIN_IDENTIFIER, "KeepAlivePlugin")?;
                _app.manage(KeepAliveHandle {
                    plugin_handle: handle,
                });
            }
            Ok(())
        })
        .build()
}
