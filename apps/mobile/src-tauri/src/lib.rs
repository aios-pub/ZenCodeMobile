// ZenCode Mobile 壳：入口解析（R7 白名单）是 Rust 侧唯一业务，
// 远控页面、登录与 bridge 全部由官方托管页面负责（R1/R9/R10）。

const PRODUCTION_REMOTE_ORIGIN: &str = "https://zcode.z.ai";
/// 上游页面要求 query 带 app_version（缺失时页面直接报 invalid connection）。
/// M1 取上游桌面检出当前版本；M4 改为从服务端动态获取。
const DEFAULT_APP_VERSION: &str = "4.2.0";
const REMOTE_PATH: &str = "/remote/v4";
/// R7：query 只保留这四个参数，其余（旧凭据、追踪参数、hash）一律剥离。
const ALLOWED_QUERY_KEYS: [&str; 4] = ["app_version", "sid", "mid", "name"];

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
        format!("{PRODUCTION_REMOTE_ORIGIN}{REMOTE_PATH}{rest}")
    } else {
        trimmed.to_string()
    };

    let mut url = url::Url::parse(&candidate).map_err(|_| "NOT_REMOTE_URL".to_string())?;
    let https = url.scheme() == "https";
    let host = url.host_str().unwrap_or("").to_ascii_lowercase();
    let path = url.path().to_string();

    // 生产入口：只接受 zcode.z.ai 的 /remote/v4（R7；旧 /remote、/remote/v3、/cn/remote 拒绝）
    if https && host == "zcode.z.ai" && path == REMOTE_PATH {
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
        .filter(|(k, _)| ALLOWED_QUERY_KEYS.contains(&k.as_ref()))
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
        url.set_query(Some(&format!("app_version={DEFAULT_APP_VERSION}")));
    } else {
        let mut ser = url::form_urlencoded::Serializer::new(String::new());
        ser.append_pair("app_version", DEFAULT_APP_VERSION);
        let extra = ser.finish();
        let existing = url.query().unwrap_or("");
        url.set_query(Some(&format!("{existing}&{extra}")));
    }
}

#[cfg(debug_assertions)]
fn is_debug_allowed(url: &url::Url, https: bool, host: &str, path: &str) -> bool {
    let _ = url;
    if path != REMOTE_PATH {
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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // 扫码插件只在移动 target 存在（crate 是 #![cfg(mobile)]，桌面为空库）。
    // mut 仅在 mobile 下被使用；桌面 target 该块被裁掉，定向 allow 而非全局。
    #[allow(unused_mut)]
    let mut builder = tauri::Builder::default();
    #[cfg(mobile)]
    {
        builder = builder
            .plugin(tauri_plugin_barcode_scanner::init())
            .plugin(tauri_plugin_mobile_keepalive::init());
    }
    builder
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![resolve_remote_url])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::resolve_remote_url;

    #[test]
    fn production_url_passes_and_strips_unknown_query() {
        let resolved = resolve_remote_url(
            "https://zcode.z.ai/remote/v4?app_version=4.2.0&sid=S1&mid=M1&name=Mac&junk=x#frag".to_string(),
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
        assert_eq!(
            resolved,
            "https://zcode.z.ai/remote/v4?app_version=4.2.0"
        );
    }

    #[test]
    fn zencode_scheme_maps_to_production() {
        let resolved =
            resolve_remote_url("zencode://remote?app_version=4.2.0&sid=S2&mid=M2&name=Mac".to_string()).unwrap();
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
}
