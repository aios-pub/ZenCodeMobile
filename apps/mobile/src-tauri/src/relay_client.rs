//! Relay V2 HTTP 客户端（M4）：按账号 JWT 拉取设备列表。
//! 类型镜像上游 `packages/shared/src/web-remote-relay/contract.ts` 的 device 结构；
//! 只实现总览所需的 list 操作，连接仍由官方页面完成（R10）。

use serde::Deserialize;

pub const PRODUCTION_API_ORIGIN: &str = "https://zcode.z.ai";

#[derive(Deserialize, Clone, Debug, Default)]
pub struct RelayDeviceMeta {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub platform: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct RelayDevice {
    pub device_sid: String,
    pub device_mid: String,
    pub online: bool,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub meta: RelayDeviceMeta,
}

#[derive(Debug)]
pub enum RelayError {
    /// JWT 失效：账号需重新登录
    ReauthRequired,
    /// relay 业务错误（code != 0）
    Business(i64, String),
    /// 网络 / 5xx / 非法响应
    Unreachable(String),
}

impl std::fmt::Display for RelayError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RelayError::ReauthRequired => write!(f, "reauth required"),
            RelayError::Business(code, msg) => write!(f, "relay error {code}: {msg}"),
            RelayError::Unreachable(detail) => write!(f, "unreachable: {detail}"),
        }
    }
}

impl RelayError {
    pub fn code(&self) -> &'static str {
        match self {
            RelayError::ReauthRequired => "REAUTH_REQUIRED",
            RelayError::Business(_, _) => "RELAY_BUSINESS",
            RelayError::Unreachable(_) => "RELAY_UNREACHABLE",
        }
    }
}

#[derive(Deserialize)]
struct Envelope {
    code: i64,
    #[serde(default)]
    msg: String,
    #[serde(default)]
    data: Option<Vec<RelayDevice>>,
}

/// GET /api/v1/remote/device（Bearer JWT）。401 → ReauthRequired。
pub async fn fetch_devices(
    origin: &str,
    jwt: &str,
    client: &reqwest::Client,
) -> Result<Vec<RelayDevice>, RelayError> {
    let url = format!("{origin}/api/v1/remote/device");
    let response = client
        .get(&url)
        .header("Authorization", format!("Bearer {jwt}"))
        .timeout(std::time::Duration::from_secs(10))
        .send()
        .await
        .map_err(|e| RelayError::Unreachable(e.to_string()))?;

    let status = response.status();
    if status == reqwest::StatusCode::UNAUTHORIZED {
        return Err(RelayError::ReauthRequired);
    }
    if !status.is_success() {
        return Err(RelayError::Unreachable(format!("http {status}")));
    }

    let envelope: Envelope = response
        .json()
        .await
        .map_err(|e| RelayError::Unreachable(format!("bad json: {e}")))?;
    if envelope.code != 0 {
        return Err(RelayError::Business(envelope.code, envelope.msg));
    }
    Ok(envelope.data.unwrap_or_default())
}

/// 扫码归属判定（00 图 3）：对每个账号的设备列表找 device_sid。
/// 只做纯逻辑选择，网络由调用方完成（可单测）。
pub enum ScanPlan {
    /// 恰好一个账号含该 sid：应用该账号槽位并直连
    Connect { account_id: String, url: String },
    /// 命中但设备离线：仍导航，由页面呈现失败页
    Offline { account_id: String, url: String },
    /// 无账号含该 sid 且所有账号凭据有效
    UnknownAccount,
    /// 有账号 401，归属不明
    ReauthNeeded,
}

pub struct AccountDevices {
    pub account_id: String,
    pub jwt_valid: bool,
    pub devices: Option<Vec<RelayDevice>>,
}

pub fn pick_account_for_sid(target_sid: &str, target_url: String, lists: &[AccountDevices]) -> ScanPlan {
    let mut hit: Option<&AccountDevices> = None;
    let mut saw_reauth = false;
    for entry in lists {
        match &entry.devices {
            Some(devices) => {
                if devices.iter().any(|d| d.device_sid == target_sid) {
                    hit = Some(entry);
                    break;
                }
            }
            None => {
                if !entry.jwt_valid {
                    saw_reauth = true;
                }
            }
        }
    }
    if let Some(entry) = hit {
        let online = entry
            .devices
            .as_ref()
            .and_then(|devices| {
                devices
                    .iter()
                    .find(|d| d.device_sid == target_sid)
                    .map(|d| d.online)
            })
            .unwrap_or(false);
        return if online {
            ScanPlan::Connect {
                account_id: entry.account_id.clone(),
                url: target_url,
            }
        } else {
            ScanPlan::Offline {
                account_id: entry.account_id.clone(),
                url: target_url,
            }
        };
    }
    if saw_reauth {
        ScanPlan::ReauthNeeded
    } else {
        ScanPlan::UnknownAccount
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(sid: &str, mid: &str, online: bool) -> RelayDevice {
        RelayDevice {
            device_sid: sid.into(),
            device_mid: mid.into(),
            online,
            created_at: 0,
            meta: RelayDeviceMeta {
                name: Some("Mac".into()),
                platform: Some("darwin".into()),
                version: Some("4.2.0".into()),
            },
        }
    }

    const URL: &str = "https://zcode.z.ai/remote/v4?app_version=4.2.0&sid=S1&mid=M1&name=Mac";

    #[test]
    fn connects_when_sid_found_online() {
        let lists = vec![AccountDevices {
            account_id: "a1".into(),
            jwt_valid: true,
            devices: Some(vec![device("S1", "M1", true)]),
        }];
        assert!(matches!(
            pick_account_for_sid("S1", URL.into(), &lists),
            ScanPlan::Connect { account_id, .. } if account_id == "a1"
        ));
    }

    #[test]
    fn offline_hit_still_navigates_via_page() {
        let lists = vec![AccountDevices {
            account_id: "a1".into(),
            jwt_valid: true,
            devices: Some(vec![device("S1", "M1", false)]),
        }];
        assert!(matches!(
            pick_account_for_sid("S1", URL.into(), &lists),
            ScanPlan::Offline { .. }
        ));
    }

    #[test]
    fn unknown_account_when_all_valid_and_no_hit() {
        let lists = vec![AccountDevices {
            account_id: "a1".into(),
            jwt_valid: true,
            devices: Some(vec![device("S9", "M9", true)]),
        }];
        assert!(matches!(
            pick_account_for_sid("S1", URL.into(), &lists),
            ScanPlan::UnknownAccount
        ));
    }

    #[test]
    fn reauth_needed_when_an_account_returns_401() {
        let lists = vec![
            AccountDevices {
                account_id: "a1".into(),
                jwt_valid: false,
                devices: None,
            },
            AccountDevices {
                account_id: "a2".into(),
                jwt_valid: true,
                devices: Some(vec![device("S9", "M9", true)]),
            },
        ];
        assert!(matches!(
            pick_account_for_sid("S1", URL.into(), &lists),
            ScanPlan::ReauthNeeded
        ));
    }

    #[test]
    fn empty_lists_mean_unknown() {
        assert!(matches!(
            pick_account_for_sid("S1", URL.into(), &[]),
            ScanPlan::UnknownAccount
        ));
    }
}
