// Learn more about Tauri commands at https://tauri.app/develop/calling-rust/
// M0 spike (a)：name 传 "spike" 时在命令线程尝试创建第二个 webview，
// 结果字符串直接返回给页面渲染（文件通道在 Android 上不可靠，见 01 验收记录）。
#[tauri::command]
fn greet(app: tauri::AppHandle, name: &str) -> String {
    if name == "spike" {
        #[cfg(any(target_os = "ios", target_os = "android"))]
        {
            use tauri::webview::WebviewWindowBuilder;
            use tauri::WebviewUrl;
            return match WebviewWindowBuilder::new(
                &app,
                "overlay",
                WebviewUrl::App("index.html".into()),
            )
            .build()
            {
                Ok(_) => "second_webview=ok".to_string(),
                Err(e) => format!("second_webview=err:{}", e),
            };
        }
        #[cfg(not(any(target_os = "ios", target_os = "android")))]
        {
            let _ = &app;
            return "second_webview=skipped-desktop".to_string();
        }
    }
    format!("Hello, {}! You've been greeted from Rust!", name)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![greet])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
