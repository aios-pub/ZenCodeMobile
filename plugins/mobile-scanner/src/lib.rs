//! ZenCode 扫码插件：zxing-android-embedded（纯本地解码，无 GMS 依赖），
//! 替代官方 barcode-scanner（其 ML Kit 走 Play Services 分发，国产无 GMS 设备失败）。
#![cfg(mobile)]

use tauri::{
    plugin::{Builder, TauriPlugin},
    Runtime,
};

#[cfg(target_os = "android")]
const PLUGIN_IDENTIFIER: &str = "dev.zencode.mobile.scanner";

/// 初始化扫码插件。iOS 使用系统 VisionKit / AVFoundation，属 M5 真机阶段。
pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("mobile-scanner")
        .setup(|_app, api| {
            #[cfg(target_os = "android")]
            api.register_android_plugin(PLUGIN_IDENTIFIER, "MobileScannerPlugin")?;
            Ok(())
        })
        .build()
}
