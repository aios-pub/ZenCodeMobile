//! 应用内检查更新（07 任务 8，2027-01-02 增补）：启动页手动触发，GET GitHub Releases
//! `releases/latest` 与当前版本比对。只比 `major.minor.patch` 数值——`-alpha` 等后缀
//! 视为同一版本号的预发布形态，tag 恒带 `v` 前缀。
//! 下载直链只取**非 debug** 的 APK asset：CI 在签名 Secrets 缺失时回退 debug 签名，
//! 而 debug 签名与已装 release 签名冲突（07 进度记录：覆盖安装报"签名异常"），
//! 宁给 release 页链接也不给装不上的包。R8：错误只透出状态码级别，响应体不进日志。

use serde::{Deserialize, Serialize};

pub const LATEST_RELEASE_API: &str =
    "https://api.github.com/repos/aios-pub/ZenCodeMobile/releases/latest";
const HTTP_TIMEOUT_SECS: u64 = 15;
const NOTES_MAX_CHARS: usize = 160;

#[derive(Serialize, Clone)]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub has_update: bool,
    /// 非 debug APK asset 直链；缺失（如只有 debug 产物）时为 None，前端回退 release 页
    pub download_url: Option<String>,
    pub release_url: String,
    /// release 说明正文折叠空白后截断（仅展示用）
    pub notes: String,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    html_url: String,
    #[serde(default)]
    assets: Vec<ReleaseAsset>,
}

#[derive(Deserialize)]
struct ReleaseAsset {
    name: String,
    browser_download_url: String,
}

/// `v0.7.17-alpha` / `0.7.17` → (0, 7, 17)。段数必须恰好 3，多余段视为非法
/// （避免把 0.7.17.1 之类误判成可比较版本）。
fn parse_version(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim();
    let core = trimmed.strip_prefix('v').unwrap_or(trimmed);
    let core = core.split(['-', '+']).next()?;
    let mut it = core.split('.');
    let major = it.next()?.parse().ok()?;
    let minor = it.next()?.parse().ok()?;
    let patch = it.next()?.parse().ok()?;
    if it.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

/// 任一侧解析失败一律返回 false——宁可不提示，不误报有更新。
fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

fn collapse_notes(raw: &str) -> String {
    raw.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(NOTES_MAX_CHARS)
        .collect()
}

fn pick_apk_asset(assets: &[ReleaseAsset]) -> Option<String> {
    let apks: Vec<&ReleaseAsset> = assets
        .iter()
        .filter(|a| {
            let name = a.name.to_ascii_lowercase();
            name.ends_with(".apk") && !name.contains("debug")
        })
        .collect();
    apks.iter()
        .find(|a| a.name.to_ascii_lowercase().contains("aarch64"))
        .or_else(|| apks.first())
        .map(|a| a.browser_download_url.clone())
}

/// 检查更新命令。async 跑线程池（AGENTS.md：同步命令在 Android 主线程执行，
/// 网络调用会阻塞 UI / 死锁 on_page_load 上下文）。
#[tauri::command]
pub async fn check_update(app: tauri::AppHandle) -> Result<UpdateInfo, String> {
    let current = app.package_info().version.to_string();
    let release = fetch_latest_release().await?;
    let has_update = is_newer(&release.tag_name, &current);
    Ok(UpdateInfo {
        current_version: current,
        latest_version: release.tag_name,
        has_update,
        download_url: pick_apk_asset(&release.assets),
        release_url: release.html_url,
        notes: release.body.map(|b| collapse_notes(&b)).unwrap_or_default(),
    })
}

async fn fetch_latest_release() -> Result<Release, String> {
    let client = reqwest::Client::new();
    let resp = client
        .get(LATEST_RELEASE_API)
        // GitHub API 要求 User-Agent；缺失会 403
        .header("User-Agent", "ZenCodeMobile")
        .header("Accept", "application/vnd.github+json")
        .timeout(std::time::Duration::from_secs(HTTP_TIMEOUT_SECS))
        .send()
        .await
        .map_err(|_| "NETWORK".to_string())?;
    let status = resp.status();
    if !status.is_success() {
        // 只透出状态码级别（R8）：403 = 限流，404 = 还没有 release
        return Err(format!("HTTP_{}", status.as_u16()));
    }
    resp.json().await.map_err(|_| "BAD_RESPONSE".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tag_plain_and_suffixed_versions() {
        assert_eq!(parse_version("v0.7.17-alpha"), Some((0, 7, 17)));
        assert_eq!(parse_version("0.7.17"), Some((0, 7, 17)));
        assert_eq!(parse_version("v1.0.0"), Some((1, 0, 0)));
        assert_eq!(parse_version("1.2.3-beta.1+build"), Some((1, 2, 3)));
        assert_eq!(parse_version("  v0.8.0  "), Some((0, 8, 0)));
        assert_eq!(parse_version(""), None);
        assert_eq!(parse_version("v1.2"), None);
        assert_eq!(parse_version("v1.2.3.4"), None);
        assert_eq!(parse_version("v1.2.x"), None);
    }

    #[test]
    fn newer_detection_numeric_only() {
        // 逐级升版本
        assert!(is_newer("v0.7.18-alpha", "0.7.17-alpha"));
        assert!(is_newer("v0.8.0", "0.7.17-alpha"));
        assert!(is_newer("v1.0.0", "0.7.17-alpha"));
        assert!(!is_newer("v0.7.18", "v0.7.18-alpha")); // 同数值不同后缀 = 同版
        // 相同 / 更旧
        assert!(!is_newer("v0.7.17-alpha", "0.7.17-alpha"));
        assert!(!is_newer("v0.7.16", "0.7.17-alpha"));
        assert!(!is_newer("v0.6.99", "0.7.17-alpha"));
        // 解析失败不误报
        assert!(!is_newer("garbage", "0.7.17-alpha"));
        assert!(!is_newer("v0.8.0", "garbage"));
    }

    #[test]
    fn apk_asset_prefers_non_debug_aarch64() {
        let mk = |name: &str| ReleaseAsset {
            name: name.to_string(),
            browser_download_url: format!("https://example.com/{name}"),
        };
        // debug 产物（Secrets 缺失回退）被排除：签名冲突装不上
        let assets = vec![mk("ZenCodeMobile-0.7.18-android-aarch64-debug.apk")];
        assert_eq!(pick_apk_asset(&assets), None);
        // 正常 release 产物命中
        let assets = vec![
            mk("ZenCodeMobile-ios-simulator.zip"),
            mk("ZenCodeMobile-0.7.18-android-aarch64.apk"),
        ];
        assert_eq!(
            pick_apk_asset(&assets),
            Some("https://example.com/ZenCodeMobile-0.7.18-android-aarch64.apk".to_string())
        );
        // 多个 APK 时优先 aarch64，否则取第一个非 debug
        let assets = vec![
            mk("app-universal.apk"),
            mk("app-aarch64.apk"),
            mk("app-armv7.apk"),
        ];
        assert_eq!(
            pick_apk_asset(&assets),
            Some("https://example.com/app-aarch64.apk".to_string())
        );
        let assets = vec![mk("app-universal.apk"), mk("app-armv7.apk")];
        assert_eq!(
            pick_apk_asset(&assets),
            Some("https://example.com/app-universal.apk".to_string())
        );
        // 非 APK 资产不算
        let assets = vec![mk("ZenCodeMobile-ios-simulator.zip")];
        assert_eq!(pick_apk_asset(&assets), None);
    }

    #[test]
    fn notes_are_collapsed_and_truncated() {
        let joined = "a   b\n\nc\t d ".trim().to_string();
        assert_eq!(collapse_notes(&joined), "a b c d");
        let long = "x".repeat(NOTES_MAX_CHARS + 50);
        assert_eq!(collapse_notes(&long).chars().count(), NOTES_MAX_CHARS);
        // 多字节字符按字符截断，不 panic（与 vault display_name 同口径）
        let multi = "中".repeat(NOTES_MAX_CHARS + 5);
        assert_eq!(collapse_notes(&multi).chars().count(), NOTES_MAX_CHARS);
        assert_eq!(collapse_notes("   "), "");
    }
}
