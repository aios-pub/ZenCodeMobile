//! ZenCode 移动保活插件：dataSync 前台服务降低后台被冻结/断网概率，
//! 外加屏幕常亮 flag。仅移动端（桌面 target 下本 crate 为空）。
//! 真正的恢复仍由官方页面 replayable 语义完成，本插件不承载业务状态。
//! 另承载壳侧会话 UI：远控页悬浮「切换账号」chip（点击经 Channel 回
//! Rust 导航回启动页账号区——无损切换，不碰官方页面 DOM，R1）。
#![cfg(mobile)]

use serde::Serialize;
use tauri::plugin::{Builder, PluginHandle, TauriPlugin};
use tauri::{Manager, Runtime};

#[cfg(target_os = "android")]
const PLUGIN_IDENTIFIER: &str = "dev.zencode.mobile.keepalive";

#[derive(Serialize)]
struct SwitcherArgs<'a> {
    handler: &'a tauri::ipc::Channel,
}

/// 插件句柄：供壳侧在回到启动页时停保活（06：启动页无保活通知），
/// 以及在远控页管理悬浮切换 chip。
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

    /// 在远控页显示悬浮「切换账号」chip；点击经 Channel 回调（Rust 导航回启动页）。
    pub fn switcher_show(&self, handler: tauri::ipc::Channel) -> Result<(), String> {
        self.plugin_handle
            .run_mobile_plugin::<()>("switcherShow", SwitcherArgs { handler: &handler })
            .map_err(|e| e.to_string())
    }

    pub fn switcher_hide(&self) -> Result<(), String> {
        self.plugin_handle
            .run_mobile_plugin::<()>("switcherHide", ())
            .map_err(|e| e.to_string())
    }

    pub fn debug_toast(&self, msg: &str) -> Result<(), String> {
        self.plugin_handle
            .run_mobile_plugin::<()>("debugToast", DebugToastArgs { msg })
            .map_err(|e| e.to_string())
    }

    /// 在远控页弹原生账号选择器（不离开当前页面）；选择结果经 switcherShow 传入的
    /// 同一 Channel 回 Rust：{"id"} 选中账号 / {"add"} 添加账号 / {"cancel"} 取消。
    pub fn show_account_picker(
        &self,
        accounts_json: &str,
        current: Option<&str>,
    ) -> Result<(), String> {
        self.plugin_handle
            .run_mobile_plugin::<()>(
                "showAccountPicker",
                AccountPickerArgs {
                    accounts_json,
                    current,
                },
            )
            .map_err(|e| e.to_string())
    }
}

#[derive(Serialize)]
struct DebugToastArgs<'a> {
    msg: &'a str,
}

/// 账号选择器参数。账号列表用 JSON 数组**字符串**而非嵌套 List：plain Jackson 对泛型
/// 字段的反序列化依赖 Signature 属性，R8 下行为不确定；Kotlin 侧用 org.json 解析最稳。
/// rename_all(camelCase) 对齐 Kotlin 侧字段名 accountsJson。
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AccountPickerArgs<'a> {
    accounts_json: &'a str,
    current: Option<&'a str>,
}

/// 停保活：无句柄（未初始化 / iOS 未实现）时为无操作。
pub fn stop<R: Runtime, M: Manager<R>>(manager: &M) -> Result<(), String> {
    if let Some(state) = manager.try_state::<KeepAliveHandle<R>>() {
        state.stop()
    } else {
        Ok(())
    }
}

/// 显示悬浮切换 chip：无句柄（iOS 未实现）时为无操作。
pub fn switcher_show<R: Runtime, M: Manager<R>>(
    manager: &M,
    handler: tauri::ipc::Channel,
) -> Result<(), String> {
    if let Some(state) = manager.try_state::<KeepAliveHandle<R>>() {
        state.switcher_show(handler)
    } else {
        Ok(())
    }
}

/// 隐藏悬浮切换 chip。
pub fn switcher_hide<R: Runtime, M: Manager<R>>(manager: &M) -> Result<(), String> {
    if let Some(state) = manager.try_state::<KeepAliveHandle<R>>() {
        state.switcher_hide()
    } else {
        Ok(())
    }
}

/// 诊断 Toast（真机定位用；无句柄时无操作）。
pub fn debug_toast<R: Runtime, M: Manager<R>>(manager: &M, msg: &str) -> Result<(), String> {
    if let Some(state) = manager.try_state::<KeepAliveHandle<R>>() {
        state.debug_toast(msg)
    } else {
        Err("keepalive handle missing".into())
    }
}

/// 弹原生账号选择器：无句柄（iOS 未实现）时为无操作。
pub fn show_account_picker<R: Runtime, M: Manager<R>>(
    manager: &M,
    accounts_json: &str,
    current: Option<&str>,
) -> Result<(), String> {
    if let Some(state) = manager.try_state::<KeepAliveHandle<R>>() {
        state.show_account_picker(accounts_json, current)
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
