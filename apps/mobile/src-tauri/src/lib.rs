//! ZenCode Mobile 壳。Rust 侧职责（R9/R11）：入口解析（R7）、多账号保险箱与凭据槽位
//! （R2/R3/R8）、保活/扫码插件注册。远控页面、登录与 bridge 全部由官方托管页面负责。

mod relay_client;
mod update_check;
mod vault;

use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::Mutex;
use tauri::webview::PageLoadEvent;
use tauri::Manager;
use vault::{VaultStore, REMOTE_BASE_URL};

// ---------- R7 入口解析 ----------

/// resolve_remote_url：把扫码 / 粘贴 / deep link 的原始字符串解析成可导航的远控 URL。
/// 错误返回给前端展示，不写日志（R8）。
#[tauri::command]
fn resolve_remote_url(raw: String) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("EMPTY_INPUT".into());
    }

    // zencode://remote?... → 映射到生产 /remote/v4（保留四个白名单参数）
    let candidate = if let Some(rest) = trimmed
        .strip_prefix("zencode://remote")
        .or_else(|| trimmed.strip_prefix("zencode://remote/"))
    {
        format!("{}{}{rest}", vault::PRODUCTION_REMOTE_ORIGIN, vault::REMOTE_PATH)
    } else {
        trimmed.to_string()
    };

    let mut url = url::Url::parse(&candidate).map_err(|_| "NOT_REMOTE_URL".to_string())?;
    let https = url.scheme() == "https";
    let host = url.host_str().unwrap_or("").to_ascii_lowercase();
    let path = url.path().to_string();

    // 生产入口：只接受 zcode.z.ai 的 /remote/v4（R7；旧 /remote、/remote/v3、/cn/remote 拒绝）
    if https && host == "zcode.z.ai" && path == vault::REMOTE_PATH {
        filter_query(&mut url);
        ensure_app_version(&mut url);
        return Ok(url.to_string());
    }

    // debug 构建额外放行本机 / 局域网（R7），供 pnpm dev 真机联调
    #[cfg(debug_assertions)]
    {
        if is_debug_allowed(&url, https, &host, &path) {
            filter_query(&mut url);
            ensure_app_version(&mut url);
            return Ok(url.to_string());
        }
    }

    // 旧版入口（V1 /remote、v3、cn 区跳转页）：给用户与「无关链接」不同的提示（03）
    if host == "zcode.z.ai"
        && (path == "/remote"
            || path == "/remote/"
            || path == "/remote/v3"
            || path.starts_with("/cn/remote"))
    {
        return Err("LEGACY_REMOTE_URL".into());
    }

    let _ = (https, host, path);
    Err("NOT_REMOTE_URL".into())
}

fn filter_query(url: &mut url::Url) {
    let kept: Vec<(String, String)> = url
        .query_pairs()
        .into_iter()
        .filter(|(k, _)| vault::ALLOWED_QUERY_KEYS.contains(&k.as_ref()))
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    if kept.is_empty() {
        url.set_query(None);
    } else {
        let mut ser = url::form_urlencoded::Serializer::new(String::new());
        for (k, v) in kept {
            ser.append_pair(&k, &v);
        }
        url.set_query(Some(&ser.finish()));
    }
    url.set_fragment(None);
}

/// 官方页面缺 app_version 时报 "Missing relay parameters"，这里统一补默认值。
fn ensure_app_version(url: &mut url::Url) {
    if url.query_pairs().into_iter().any(|(k, _)| k == "app_version") {
        return;
    }
    if url.query().is_none() {
        url.set_query(Some(&format!(
            "app_version={}",
            vault::DEFAULT_APP_VERSION
        )));
    } else {
        let mut ser = url::form_urlencoded::Serializer::new(String::new());
        ser.append_pair("app_version", vault::DEFAULT_APP_VERSION);
        let extra = ser.finish();
        let existing = url.query().unwrap_or("");
        url.set_query(Some(&format!("{existing}&{extra}")));
    }
}

#[cfg(debug_assertions)]
fn is_debug_allowed(url: &url::Url, https: bool, host: &str, path: &str) -> bool {
    let _ = url;
    if path != vault::REMOTE_PATH {
        return false;
    }
    let scheme_ok = https || url.scheme() == "http";
    let host_ok = host == "localhost"
        || host == "127.0.0.1"
        || host == "10.0.2.2"
        || host.ends_with(".local")
        || host.starts_with("192.168.")
        || host.starts_with("10.")
        || host
            .strip_prefix("172.")
            .and_then(|rest| rest.split('.').next())
            .and_then(|second| second.parse::<u8>().ok())
            .is_some_and(|second| (16..=31).contains(&second));
    scheme_ok && host_ok
}

// ---------- 多账号保险箱（R2/R3）----------

#[derive(Serialize, Clone)]
struct AccountView {
    id: String,
    provider: String,
    display_name: String,
    jwt_exp: i64,
}

#[derive(Serialize, Clone)]
struct VaultView {
    accounts: Vec<AccountView>,
    current: Option<String>,
}

fn vault_view(store: &VaultStore) -> VaultView {
    let mut accounts: Vec<AccountView> = store
        .vault
        .accounts
        .values()
        .map(|a| AccountView {
            id: a.id.clone(),
            provider: a.provider.clone(),
            display_name: a.display_name.clone(),
            jwt_exp: a.jwt_exp,
        })
        .collect();
    // 有效期长的在前（近似最近登录）
    accounts.sort_by_key(|a| std::cmp::Reverse(a.jwt_exp));
    VaultView {
        accounts,
        current: store.vault.current.clone(),
    }
}

/// 保险箱文件路径缓存：`app_data_dir()` 在非命令上下文（deep link 线程）不可用，
/// Android 下兜底到固定沙箱路径（appId 已在 M6 前定稿 dev.zencode.mobile）。
struct VaultPath(Mutex<Option<std::path::PathBuf>>);

fn vault_path(app: &impl Manager<tauri::Wry>) -> Result<std::path::PathBuf, String> {
    {
        let state = app.state::<VaultPath>();
        let cached = state.0.lock().unwrap();
        if let Some(p) = cached.as_ref() {
            return Ok(p.clone());
        }
    }
    let resolved = match app.path().app_data_dir() {
        Ok(dir) if !dir.as_os_str().is_empty() => Some(dir.join("vault.json")),
        _ => None,
    };
    let path = resolved.unwrap_or_else(|| {
        #[cfg(target_os = "android")]
        {
            std::path::PathBuf::from("/data/data/dev.zencode.mobile/vault.json")
        }
        #[cfg(not(target_os = "android"))]
        {
            std::path::PathBuf::from("vault.json")
        }
    });
    {
        let state = app.state::<VaultPath>();
        *state.0.lock().unwrap() = Some(path.clone());
    }
    Ok(path)
}

fn load_store_at(app: &impl Manager<tauri::Wry>) -> Result<VaultStore, String> {
    VaultStore::load_store(app.app_handle(), vault_path(app)?)
}

/// 远控页捕获回调（remote-vault-bridge capability 仅放行此命令，R6）。
#[tauri::command]
async fn vault_capture(
    webview: tauri::WebviewWindow,
    snapshot: BTreeMap<String, String>,
) -> Result<VaultView, String> {
    let mut store = load_store_at(&webview)?;
    store.upsert_from_snapshot(&snapshot)?;
    Ok(vault_view(&store))
}

#[tauri::command]
async fn vault_list(webview: tauri::WebviewWindow) -> Result<VaultView, String> {
    let store = load_store_at(&webview)?;
    Ok(vault_view(&store))
}

#[tauri::command]
async fn vault_remove(webview: tauri::WebviewWindow, id: String) -> Result<VaultView, String> {
    let mut store = load_store_at(&webview)?;
    store.remove(&id)?;
    Ok(vault_view(&store))
}

/// 切换账号的共享实现（启动页命令与远控页原生账号选择器共用）：置 pending Apply →
/// 导航到远控页 → on_page_load 应用槽位 → 二次导航（00 图 2）。
/// 含 run_mobile_plugin（load_store），调用方须在非主线程。
fn start_connect(window: &tauri::WebviewWindow, id: &str) -> Result<(), String> {
    let store = load_store_at(window)?;
    if !store.vault.accounts.contains_key(id) {
        return Err("ACCOUNT_NOT_FOUND".into());
    }
    window
        .app_handle()
        .state::<PendingNav>()
        .set_apply(id.to_string(), REMOTE_BASE_URL.to_string());
    let url = REMOTE_BASE_URL
        .parse::<tauri::Url>()
        .map_err(|e| e.to_string())?;
    window.navigate(url).map_err(|e| e.to_string())
}

/// 添加账号的共享实现：置 pending LoginFresh → 导航远控页 → on_page_load 清空槽位 → 刷新出登录门禁。
fn start_add_account(window: &tauri::WebviewWindow) -> Result<(), String> {
    window.app_handle().state::<PendingNav>().set_login_fresh();
    let url = REMOTE_BASE_URL
        .parse::<tauri::Url>()
        .map_err(|e| e.to_string())?;
    window.navigate(url).map_err(|e| e.to_string())
}

#[tauri::command]
async fn connect_account(window: tauri::WebviewWindow, id: String) -> Result<(), String> {
    start_connect(&window, &id)
}

#[tauri::command]
async fn add_account(window: tauri::WebviewWindow) -> Result<(), String> {
    start_add_account(&window)
}

// ---------- M4：设备总览与扫码归属判定 ----------

/// debug 构建下 provider 为 "fake-relay" 的账号走本机假 relay（adb reverse tcp:8888），
/// 供模拟器验证总览正路径；release 恒为生产 origin。
fn relay_origin_for(provider: &str) -> String {
    #[cfg(debug_assertions)]
    {
        if provider == "fake-relay" {
            return "http://127.0.0.1:8888".to_string();
        }
    }
    let _ = provider;
    relay_client::PRODUCTION_API_ORIGIN.to_string()
}

#[derive(Serialize, Clone)]
struct DeviceView {
    sid: String,
    mid: String,
    name: String,
    platform: String,
    version: String,
    online: bool,
}

#[derive(Serialize, Clone)]
struct AccountOverview {
    account_id: String,
    display_name: String,
    error: Option<String>,
    devices: Vec<DeviceView>,
}

#[tauri::command]
async fn overview_fetch(webview: tauri::WebviewWindow) -> Result<Vec<AccountOverview>, String> {
    let store = load_store_at(&webview)?;
    let client = reqwest::Client::new();
    let mut out = Vec::new();
    for account in store.vault.accounts.values() {
        let origin = relay_origin_for(&account.provider);
        let jwt = account
            .snapshot
            .get("zcodejwttoken")
            .cloned()
            .unwrap_or_default();
        let mut view = AccountOverview {
            account_id: account.id.clone(),
            display_name: account.display_name.clone(),
            error: None,
            devices: Vec::new(),
        };
        if jwt.is_empty() {
            view.error = Some("REAUTH_REQUIRED".into());
        } else {
            match relay_client::fetch_devices(&origin, &jwt, &client).await {
                Ok(mut devices) => {
                    devices.sort_by_key(|d| std::cmp::Reverse(d.created_at));
                    view.devices = devices
                        .iter()
                        .map(|d| DeviceView {
                            sid: d.device_sid.clone(),
                            mid: d.device_mid.clone(),
                            name: d.meta.name.clone().unwrap_or_default(),
                            platform: d.meta.platform.clone().unwrap_or_default(),
                            version: d.meta.version.clone().unwrap_or_default(),
                            online: d.online,
                        })
                        .collect();
                }
                Err(e) => view.error = Some(format!("{}: {}", e.code(), e)),
            }
        }
        out.push(view);
    }
    Ok(out)
}

#[derive(Serialize, Clone)]
struct ScanPlanView {
    status: String,
    account_id: Option<String>,
    url: Option<String>,
    /// 每账号 relay 判定详情（真机定位用：unknown_account / reauth 时前端随文案透出，
    /// 不含任何凭据内容，仅 display_name + 错误码，符合 R8）。
    errors: Vec<String>,
}

/// 扫码归属判定：解析 → 各账号拉设备 → 找 device_sid（R4 判定一次性，不轮询）。
#[tauri::command]
async fn plan_scan_target(
    webview: tauri::WebviewWindow,
    raw: String,
) -> Result<ScanPlanView, String> {
    plan_for_raw(webview.app_handle().clone(), raw).await
}

/// 归属判定公共实现：扫码与 deep link 共用（00 图 3）。
async fn plan_for_raw(app: tauri::AppHandle, raw: String) -> Result<ScanPlanView, String> {
    let resolved = resolve_remote_url(raw)?;
    let parsed = url::Url::parse(&resolved).map_err(|e| e.to_string())?;
    let sid = parsed
        .query_pairs()
        .find(|(k, _)| k == "sid")
        .map(|(_, v)| v.into_owned());
    let Some(sid) = sid else {
        // 无 sid：直接以当前槽位打开设备列表
        return Ok(ScanPlanView {
            status: "open_list".into(),
            account_id: None,
            url: Some(resolved),
            errors: Vec::new(),
        });
    };
    let store = load_store_at(&app)?;
    let client = reqwest::Client::new();
    let mut lists = Vec::new();
    let mut errors = Vec::new();
    for account in store.vault.accounts.values() {
        let origin = relay_origin_for(&account.provider);
        let jwt = account
            .snapshot
            .get("zcodejwttoken")
            .cloned()
            .unwrap_or_default();
        if jwt.is_empty() {
            errors.push(format!("{}: 无JWT", account.display_name));
            lists.push(relay_client::AccountDevices {
                account_id: account.id.clone(),
                jwt_valid: false,
                devices: None,
            });
            continue;
        }
        let devices = match relay_client::fetch_devices(&origin, &jwt, &client).await {
            Ok(devices) => Some(devices),
            Err(relay_client::RelayError::ReauthRequired) => {
                errors.push(format!("{}: 需重新登录(401)", account.display_name));
                lists.push(relay_client::AccountDevices {
                    account_id: account.id.clone(),
                    jwt_valid: false,
                    devices: None,
                });
                continue;
            }
            Err(e) => {
                // 截断错误详情（网络报错可能很长），仅状态码级别信息，无凭据（R8）
                let detail = e.to_string().chars().take(80).collect::<String>();
                errors.push(format!("{}: {}: {}", account.display_name, e.code(), detail));
                None
            }
        };
        lists.push(relay_client::AccountDevices {
            account_id: account.id.clone(),
            jwt_valid: true,
            devices,
        });
    }
    let plan = relay_client::pick_account_for_sid(&sid, resolved, &lists);
    Ok(match plan {
        relay_client::ScanPlan::Connect { account_id, url } => ScanPlanView {
            status: "connect".into(),
            account_id: Some(account_id),
            url: Some(url),
            errors,
        },
        relay_client::ScanPlan::Offline { account_id, url } => ScanPlanView {
            status: "offline".into(),
            account_id: Some(account_id),
            url: Some(url),
            errors,
        },
        relay_client::ScanPlan::UnknownAccount => ScanPlanView {
            status: "unknown_account".into(),
            account_id: None,
            url: None,
            errors,
        },
        relay_client::ScanPlan::ReauthNeeded => ScanPlanView {
            status: "reauth".into(),
            account_id: None,
            url: None,
            errors,
        },
    })
}

/// 连接指定设备：应用账号槽位后直连目标 URL（含 sid）。
#[tauri::command]
async fn connect_device(
    window: tauri::WebviewWindow,
    account_id: String,
    target_url: String,
) -> Result<(), String> {
    // target_url 必须再次通过白名单（R7），不信任 UI 传入
    let checked = resolve_remote_url(target_url)?;
    window
        .app_handle()
        .state::<PendingNav>()
        .set_apply(account_id, checked);
    let url = REMOTE_BASE_URL.parse::<tauri::Url>().map_err(|e| e.to_string())?;
    window.navigate(url).map_err(|e| e.to_string())
}

// ---------- M5：deep link（zencode://）----------

/// deep link 处理：归属判定 → 命中即切槽位直连；未命中/异常则回启动页并向前端发状态事件。
#[cfg_attr(not(mobile), allow(dead_code))]
fn handle_deep_link(app: tauri::AppHandle, url: tauri::Url) {
    use tauri::Emitter;
    let raw = url.to_string();
    tauri::async_runtime::spawn(async move {
        let plan = plan_for_raw(app.clone(), raw)
            .await
            .unwrap_or(ScanPlanView {
                status: "error".into(),
                account_id: None,
                url: None,
                errors: Vec::new(),
            });
        let _ = app.emit("deep-link-status", &plan);
        if matches!(plan.status.as_str(), "connect" | "offline") {
            if let (Some(id), Some(target)) = (plan.account_id.clone(), plan.url.clone()) {
                let checked = resolve_remote_url(target).unwrap_or_else(|_| {
                    plan.url.clone().unwrap_or_else(|| REMOTE_BASE_URL.to_string())
                });
                app.state::<PendingNav>().set_apply(id, checked);
                if let Some(window) = app.get_webview_window("main")
                    && let Ok(u) = REMOTE_BASE_URL.parse::<tauri::Url>() {
                        let _ = window.navigate(u);
                    }
            }
        } else {
            // 未命中 / 需重登 / open_list：回启动页（launcher 能显示状态与账号列表）
            // 本地页 origin 平台各异：Android WebView 是 http://tauri.localhost，iOS 是 tauri://；
            // 用错形式会被 WebView 当外部地址，落到 chrome-error 页（真机复现）。
            #[cfg(target_os = "android")]
            const LAUNCHER_HOME: &str = "http://tauri.localhost/";
            #[cfg(not(target_os = "android"))]
            const LAUNCHER_HOME: &str = "tauri://localhost/";
            if let Some(window) = app.get_webview_window("main")
                && !window
                    .url()
                    .is_ok_and(|u| u.as_str().starts_with(LAUNCHER_HOME.trim_end_matches('/')))
                    && let Ok(u) = LAUNCHER_HOME.parse::<tauri::Url>()
            {
                let _ = window.navigate(u);
            }
        }
    });
}

/// 导航意图状态机（00 图 2 / 图 3 的壳侧实现）。
struct PendingNav(Mutex<Option<Pending>>);

enum Pending {
    /// 应用槽位后 replace 到 target_url（base URL 或带 sid 的直连 URL）
    Apply { id: String, target_url: String },
    LoginFresh { cleared: bool },
}

impl PendingNav {
    fn set_apply(&self, id: String, target_url: String) {
        *self.0.lock().unwrap() = Some(Pending::Apply { id, target_url });
    }
    fn set_login_fresh(&self) {
        *self.0.lock().unwrap() = Some(Pending::LoginFresh { cleared: false });
    }
    fn set_login_fresh_cleared(&self) {
        *self.0.lock().unwrap() = Some(Pending::LoginFresh { cleared: true });
    }
    fn take(&self) -> Option<Pending> {
        self.0.lock().unwrap().take()
    }
}

fn schedule_capture(webview: &tauri::Webview<tauri::Wry>, delays_secs: [u64; 2]) {
    let handle = webview.clone();
    let script = vault::capture_script();
    std::thread::spawn(move || {
        for delay in delays_secs {
            std::thread::sleep(std::time::Duration::from_secs(delay));
            // 登录/换号是异步写 token，load 完成后再补拍（有界，非轮询）。
            let _ = handle.eval(&script);
        }
    });
}

/// chip 可见性同步循环的代数：每次远控页加载 +1，旧循环发现自己过期即退出（避免叠加）。
#[cfg(mobile)]
static CHIP_SYNC_GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// chip 只在「选择电脑」页显示：上游路由 `/remote/v4`（容忍尾斜杠）且**无 `sid` 参数**。
/// 选中电脑后上游 `history.replaceState` 写入 sid/mid/name 进入任务页，返回时再删掉
/// （packages/web/src/web-remote-control/app/webRemoteControlEntry.ts:214/279）。
/// 登录门禁与「选择电脑」共用同一 URL，无法按 URL 区分；登录页中部只有一个按钮，
/// 右下角 chip 不构成遮挡，且在门禁页切换已保存账号正是用户所需。
#[cfg_attr(not(mobile), allow(dead_code))]
fn chip_visible_for(url: &tauri::Url) -> bool {
    let path = url.path().trim_end_matches('/');
    path == vault::REMOTE_PATH && !url.query_pairs().any(|(k, _)| k == "sid")
}

/// 构造 chip / 选择器回传的 Channel：{"tapped"} 弹选择器、{"id"} 切换、{"add"} 添加账号。
/// 处理含 run_mobile_plugin（非主线程），投独立线程。
#[cfg(mobile)]
fn make_switcher_channel(app: &tauri::AppHandle) -> tauri::ipc::Channel {
    let channel_app = app.clone();
    tauri::ipc::Channel::new(move |body| {
        let msg = body.deserialize::<serde_json::Value>()?;
        let app = channel_app.clone();
        std::thread::spawn(move || handle_switcher_message(app, msg));
        Ok(())
    })
}

/// 跟随 URL 同步 chip 可见性：每 600ms 读一次 `webview.url()`（Android 走 JNI
/// `WebView.getUrl()`，反映 replaceState；纯本地调用，无网络），只在可见性变化时
/// 调插件（show/hide 均幂等）。离开远控页（回启动页等，由 on_page_load 的 hide 路径
/// 接管）或被新一代循环取代即退出；url() 连续超时达上限也退出，避免悬挂线程。
#[cfg(mobile)]
fn sync_chip_visibility(webview: tauri::Webview<tauri::Wry>, generation: u64) {
    use std::sync::atomic::Ordering;
    use tauri_plugin_mobile_keepalive::{debug_toast, switcher_hide, switcher_show};
    std::thread::spawn(move || {
        let app = webview.app_handle().clone();
        let mut last: Option<bool> = None;
        let mut consecutive_errors = 0u32;
        loop {
            if CHIP_SYNC_GENERATION.load(Ordering::SeqCst) != generation {
                return;
            }
            let Ok(url) = webview.url() else {
                consecutive_errors += 1;
                if consecutive_errors > 20 {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(600));
                continue;
            };
            consecutive_errors = 0;
            // 离开 zcode 托管页：不再同步（启动页的 hide 由 on_page_load 负责）
            if !url.as_str().contains("zcode.z.ai") {
                return;
            }
            let visible = chip_visible_for(&url);
            if last != Some(visible) {
                last = Some(visible);
                let result = if visible {
                    switcher_show(&app, make_switcher_channel(&app))
                } else {
                    switcher_hide(&app)
                };
                if let Err(e) = result {
                    let _ = debug_toast(&app, &format!("chip-err: {e}"));
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(600));
        }
    });
}

/// 远控页原生 chip / 账号选择器经 Channel 回传的消息（在独立线程执行）：
/// {"tapped"} 读保险箱弹原生选择器；{"id"} 无损切换到该账号；{"add"} 添加账号；
/// {"cancel"} 原地不动。失败以 Toast 透出原因，不吞掉。
#[cfg(mobile)]
fn handle_switcher_message(app: tauri::AppHandle, msg: serde_json::Value) {
    use tauri_plugin_mobile_keepalive::{debug_toast, show_account_picker};
    let truthy = |k: &str| msg.get(k).is_some_and(|v| v.as_bool() == Some(true));

    if truthy("tapped") {
        // 点击即补拍：覆盖"页面已登录但保险箱未捕获"的场景（从旧版本升级后页面未重载、
        // 登录在页面内完成而 on_page_load 捕获未命中等）。捕获是异步 IPC（页面 → vault_capture
        // → 加密落盘），给它一点时间再读保险箱；等不到也只是显示上一次的状态，下次点击即新。
        let script = vault::capture_script();
        if let Some(w) = app.get_webview_window("main") {
            let _ = w.eval(&script);
            std::thread::sleep(std::time::Duration::from_millis(450));
        }
        match load_store_at(&app) {
            Ok(store) => {
                let view = vault_view(&store);
                let now = vault::now();
                let items: Vec<serde_json::Value> = view
                    .accounts
                    .iter()
                    .map(|a| {
                        serde_json::json!({
                            "id": a.id,
                            "name": if a.display_name.is_empty() { a.id.clone() } else { a.display_name.clone() },
                            "provider": a.provider,
                            // 与启动页徽章同口径：有 exp 且已到期
                            "expired": a.jwt_exp > 0 && a.jwt_exp <= now,
                        })
                    })
                    .collect();
                let json = serde_json::to_string(&items).unwrap_or_else(|_| "[]".into());
                if let Err(e) = show_account_picker(&app, &json, view.current.as_deref()) {
                    let _ = debug_toast(&app, &format!("picker-err: {e}"));
                }
            }
            Err(e) => {
                let _ = debug_toast(&app, &format!("picker-err: {e}"));
            }
        }
        return;
    }

    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    if let Some(id) = msg.get("id").and_then(|v| v.as_str()) {
        if let Err(e) = start_connect(&window, id) {
            let _ = debug_toast(&app, &format!("switch-err: {e}"));
        }
        return;
    }
    if truthy("add")
        && let Err(e) = start_add_account(&window)
    {
        let _ = debug_toast(&app, &format!("switch-err: {e}"));
    }
}

// ---------- 应用入口 ----------

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // 扫码 / 保活插件只在移动 target 存在（crate 均 #![cfg(mobile)]，桌面为空库）。
    // mut 仅在 mobile 下被使用；桌面 target 该块被裁掉，定向 allow 而非全局。
    #[allow(unused_mut)]
    let mut builder = tauri::Builder::default();
    #[cfg(mobile)]
    {
        builder = builder
            .plugin(tauri_plugin_mobile_scanner::init())
            .plugin(tauri_plugin_mobile_keepalive::init())
            .plugin(tauri_plugin_mobile_secure_store::init())
            .plugin(tauri_plugin_deep_link::init());
    }

    builder
        .setup(|_app| {
            // M5 deep link：运行时接收 + 冷启动 pending（启动页就绪后 3 秒处理）
            #[cfg(mobile)]
            {
                use tauri_plugin_deep_link::DeepLinkExt;
                let app = &mut *_app;
                let handle = app.handle().clone();
                app.deep_link().on_open_url(move |event| {
                    for url in event.urls() {
                        handle_deep_link(handle.clone(), url.clone());
                    }
                });
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    // 冷启动 3 秒 + webview 就绪重试：window 未创建时 deep link 只能降级
                    std::thread::sleep(std::time::Duration::from_secs(3));
                    if let Ok(Some(urls)) = handle.deep_link().get_current() {
                        for url in urls {
                            for attempt in 0..3 {
                                if handle.get_webview_window("main").is_some() {
                                    handle_deep_link(handle.clone(), url.clone());
                                    break;
                                }
                                std::thread::sleep(std::time::Duration::from_secs(2 * (attempt + 1)));
                            }
                        }
                    }
                });
            }
            Ok(())
        })
        .plugin(tauri_plugin_opener::init())
        .manage(PendingNav(Mutex::new(None)))
        .manage(VaultPath(Mutex::new(None)))
        .invoke_handler(tauri::generate_handler![
            resolve_remote_url,
            vault_capture,
            vault_list,
            vault_remove,
            connect_account,
            add_account,
            connect_device,
            overview_fetch,
            plan_scan_target,
            update_check::check_update
        ])
        .on_page_load(|webview, payload| {
            // 远控页加载完成：按导航意图应用/清空槽位，并常规捕获会话（R2）。
            if let PageLoadEvent::Finished = payload.event() {
                let url = payload.url().to_string();
                // 回到启动页（goBack / deep link 回退）：停前台服务与屏幕常亮
                // （06：启动页无保活通知；真机 22:26 反馈）。
                // run_mobile_plugin 会把 JNI 调用投递到 Android 主线程并阻塞等待，
                // 而本回调在主线程执行——直接调 = 死锁白屏（v0.7.8 真机根因），
                // 因此统一投独立线程。
                #[cfg(mobile)]
                {
                    #[cfg(target_os = "android")]
                    const LAUNCHER_HOME: &str = "http://tauri.localhost";
                    #[cfg(not(target_os = "android"))]
                    const LAUNCHER_HOME: &str = "tauri://localhost";
                    if url.starts_with(LAUNCHER_HOME) {
                        let app = webview.app_handle().clone();
                        std::thread::spawn(move || {
                            if let Err(e) = tauri_plugin_mobile_keepalive::stop(&app) {
                                let _ = tauri_plugin_mobile_keepalive::debug_toast(
                                    &app,
                                    &format!("ka-stop-err: {}", e),
                                );
                            }
                            let _ = tauri_plugin_mobile_keepalive::switcher_hide(&app);
                        });
                        return;
                    }
                }
                // 远控会话页（启动页之外的任何 http/https 页面）：启动 chip 可见性同步——
                // chip 只在「选择电脑」页出现（用户反馈 2027-01-02：其它页会遮挡操作）。
                // 上游用 history.replaceState 在「选择电脑」↔ 任务页之间切换（不触发
                // on_page_load），所以用跟随 URL 的同步循环而非一次性判断。
                // 不按域名判断是否启动——登录在外部浏览器完成、WebView 内全是客户端切换；
                // 域名门槛只留给下方的凭据槽位操作。
                #[cfg(mobile)]
                {
                    if url.starts_with("https://") || url.starts_with("http://") {
                        let generation = CHIP_SYNC_GENERATION.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
                        sync_chip_visibility(webview.clone(), generation);
                    }
                }
                // 凭据槽位操作只在 zcode 托管 origin 进行：凭据不得写入其他 origin 的 localStorage。
                if !url.contains("zcode.z.ai") {
                    return;
                }
                let app = webview.app_handle().clone();
                let pending = app.state::<PendingNav>();
                let pending_taken = pending.take();
                match pending_taken {
                    Some(Pending::Apply { id, target_url }) => {
                        // load_store → secure_read 同样走 run_mobile_plugin：投独立线程
                        let webview = webview.clone();
                        std::thread::spawn(move || {
                            let store = match load_store_at(&app) {
                                Ok(s) => s,
                                Err(_) => return,
                            };
                            if let Some(account) = store.vault.accounts.get(&id) {
                                let _ = webview.eval(vault::apply_slot_script(&account.snapshot));
                                let _ = webview.eval(format!(
                                    "location.replace({});",
                                    serde_json::to_string(&target_url).unwrap_or_default()
                                ));
                            }
                            // apply 后页面用已注入的会话直连；capture 由二次加载常规触发。
                        });
                    }
                    Some(Pending::LoginFresh { cleared }) => {
                        if !cleared {
                            let _ = webview.eval(vault::clear_slot_script());
                            let _ = webview.eval(format!(
                                "location.replace({});",
                                serde_json::to_string(REMOTE_BASE_URL).unwrap_or_default()
                            ));
                            pending.set_login_fresh_cleared();
                            // 清空后的第二次加载出登录门禁；有界补拍捕获登录结果
                            schedule_capture(webview, [3, 8]);
                        }
                    }
                    None => {
                        // 常规加载：尝试捕获会话（脚本自带 JWT 存在性守卫）
                        let _ = webview.eval(vault::capture_script());
                    }
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

// ---------- 测试 ----------

#[cfg(test)]
mod tests {
    use super::vault;
    use super::resolve_remote_url;

    #[test]
    fn production_url_passes_and_strips_unknown_query() {
        let resolved = resolve_remote_url(
            "https://zcode.z.ai/remote/v4?app_version=4.2.0&sid=S1&mid=M1&name=Mac&junk=x#frag"
                .to_string(),
        )
        .unwrap();
        assert!(resolved.starts_with("https://zcode.z.ai/remote/v4?"));
        assert!(resolved.contains("sid=S1"));
        assert!(resolved.contains("mid=M1"));
        assert!(resolved.contains("name=Mac"));
        assert!(resolved.contains("app_version=4.2.0"));
        assert!(!resolved.contains("junk"));
        assert!(!resolved.contains("frag"));
    }

    #[test]
    fn bare_remote_v4_is_accepted_with_default_app_version() {
        let resolved = resolve_remote_url("https://zcode.z.ai/remote/v4".to_string()).unwrap();
        assert_eq!(resolved, "https://zcode.z.ai/remote/v4?app_version=4.2.0");
    }

    #[test]
    fn zencode_scheme_maps_to_production() {
        let resolved = resolve_remote_url(
            "zencode://remote?app_version=4.2.0&sid=S2&mid=M2&name=Mac".to_string(),
        )
        .unwrap();
        assert!(resolved.starts_with("https://zcode.z.ai/remote/v4?"));
        assert!(resolved.contains("sid=S2"));
    }

    #[test]
    fn legacy_paths_get_the_legacy_error() {
        for raw in [
            "https://zcode.z.ai/remote",
            "https://zcode.z.ai/remote/v3",
            "https://zcode.z.ai/cn/remote/v4",
        ] {
            assert_eq!(
                resolve_remote_url(raw.to_string()).unwrap_err(),
                "LEGACY_REMOTE_URL",
                "legacy copy for: {raw}"
            );
        }
    }

    #[test]
    fn foreign_links_are_rejected_as_not_remote() {
        for raw in [
            "https://evil.com/remote/v4",
            "http://zcode.z.ai/remote/v4",
            "file:///remote/v4",
        ] {
            assert_eq!(
                resolve_remote_url(raw.to_string()).unwrap_err(),
                "NOT_REMOTE_URL",
                "generic rejection for: {raw}"
            );
        }
    }

    #[test]
    fn empty_input_is_rejected() {
        assert_eq!(resolve_remote_url("   ".into()).unwrap_err(), "EMPTY_INPUT");
    }

    #[cfg(debug_assertions)]
    #[test]
    fn debug_build_allows_localhost_only() {
        assert!(resolve_remote_url("http://localhost:1420/remote/v4".to_string()).is_ok());
        assert!(resolve_remote_url("http://192.168.1.5:1420/remote/v4".to_string()).is_ok());
        assert!(resolve_remote_url("http://evil.com/remote/v4".to_string()).is_err());
    }

    #[test]
    fn clear_script_removes_slot_keys_only() {
        let script = vault::clear_slot_script();
        assert!(script.contains("zcodejwttoken"));
        assert!(script.contains("oauth_pending_logins"));
    }

    #[test]
    fn chip_only_on_device_list_route() {
        let visible = |s: &str| super::chip_visible_for(&s.parse::<tauri::Url>().unwrap());
        // 「选择电脑」页：/remote/v4 无 sid（容忍尾斜杠）
        assert!(visible("https://zcode.z.ai/remote/v4?app_version=4.2.0"));
        assert!(visible("https://zcode.z.ai/remote/v4"));
        assert!(visible("https://zcode.z.ai/remote/v4/"));
        // 选中电脑后 replaceState 写入 sid → 任务页，隐藏（用户反馈：其它页会遮挡操作）
        assert!(!visible(
            "https://zcode.z.ai/remote/v4?app_version=4.2.0&sid=S1&mid=M1&name=Mac"
        ));
        // 其它路径与启动页隐藏
        assert!(!visible("https://zcode.z.ai/remote/v4/callback?code=x"));
        assert!(!visible("https://zcode.z.ai/"));
        assert!(!visible("http://tauri.localhost/"));
    }
}
