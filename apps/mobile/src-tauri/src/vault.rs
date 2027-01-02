//! ZenCode 多账号保险箱（R2/R3/R8）：
//! - 唯一 owner：Rust 保险箱（移动端经 AndroidKeyStore AES-GCM 加密落盘，
//!   见 mobile-secure-store 插件；桌面/测试回落明文文件，仅开发用途）
//! - 槽位 = `zcodejwttoken` + 全部 `oauth:*` 的全量快照，`oauth_pending_logins` 除外
//! - 捕获：远控页 on_page_load 后 eval capture_script，页面经 vault_capture 上报
//! - 应用/清空：launcher 触发状态机，在远控 origin 上 eval 后再二次导航

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
#[cfg(mobile)]
use tauri::Manager;

/// 加密存储内的保险箱文件名（AndroidKeyStore AES-GCM，见 mobile-secure-store 插件）。
#[cfg(mobile)]
pub const VAULT_FILE: &str = "vault.json";

#[cfg(mobile)]
fn secure_read(app: &tauri::AppHandle<tauri::Wry>, path: &std::path::Path) -> Option<String> {
    let state = app.try_state::<tauri_plugin_mobile_secure_store::SecureStore>()?;
    // read_file 返回 Result<Option<String>, String>：ok() 后需 flatten 成 Option<String>
    state.read_file(path, VAULT_FILE).ok().flatten()
}

#[cfg(mobile)]
fn secure_write(app: &tauri::AppHandle<tauri::Wry>, path: &std::path::Path, content: &str) -> bool {
    app.try_state::<tauri_plugin_mobile_secure_store::SecureStore>()
        .map(|s| s.write_file(path, VAULT_FILE, content).is_ok())
        .unwrap_or(false)
}

pub const PRODUCTION_REMOTE_ORIGIN: &str = "https://zcode.z.ai";
pub const REMOTE_PATH: &str = "/remote/v4";
pub const REMOTE_BASE_URL: &str = "https://zcode.z.ai/remote/v4?app_version=4.2.0";
/// 上游页面要求 query 带 app_version（缺失时页面直接报 invalid connection）。
/// M3 取上游桌面检出当前版本；M4 改为从服务端动态获取。
pub const DEFAULT_APP_VERSION: &str = "4.2.0";
/// R7：query 只保留这四个参数，其余剥离。
pub const ALLOWED_QUERY_KEYS: [&str; 4] = ["app_version", "sid", "mid", "name"];

/// R3：槽位键前缀与例外
const SLOT_TOKEN_KEY: &str = "zcodejwttoken";
const SLOT_PREFIX: &str = "oauth:";
const SLOT_EXCLUDED: &str = "oauth_pending_logins";

/// 上游 3.18+ 凭据契约（packages/web/src/auth/browserOAuthCredentialRepo.ts）：
/// 登录成功只把整份会话写进**单个 JSON blob** `oauth:browser_session`
/// （{version:1, provider, userInfo, zcodeJwtToken, revision}），不再单独写 `zcodejwttoken`；
/// 旧的 `zcodejwttoken` + `oauth:active_provider` + `oauth:<provider>:user_info` 布局只剩兼容读取。
/// 壳此前只认旧布局 → 捕获脚本 has 标志永远为 false、upsert 报 NO_JWT → 保险箱恒为空
/// （v0.7.8–v0.7.16 真机"切换账号"无账号可切的根因，2027-01-02 对照上游源码坐实）。
const BROWSER_SESSION_KEY: &str = "oauth:browser_session";

fn is_slot_key(key: &str) -> bool {
    key == SLOT_TOKEN_KEY || (key.starts_with(SLOT_PREFIX) && key != SLOT_EXCLUDED)
}

/// 快照里解析出的会话材料（token + 渠道 + 用户资料），来源可能是 blob 或旧布局键。
struct SessionMaterial {
    token: String,
    provider: String,
    user_info: Option<serde_json::Value>,
}

/// 优先 `oauth:browser_session` blob，缺失/损坏时回落旧布局键。
fn session_material(snapshot: &BTreeMap<String, String>) -> Result<SessionMaterial, &'static str> {
    if let Some(raw) = snapshot
        .get(BROWSER_SESSION_KEY)
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        && let Ok(session) = serde_json::from_str::<serde_json::Value>(raw)
        && let Some(token) = session
            .get("zcodeJwtToken")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    {
        return Ok(SessionMaterial {
            token,
            provider: session
                .get("provider")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            user_info: session.get("userInfo").cloned(),
        });
    }
    let token = snapshot
        .get(SLOT_TOKEN_KEY)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or("NO_JWT")?;
    let user_info = snapshot
        .iter()
        .find(|(k, _)| k.ends_with(":user_info"))
        .and_then(|(_, v)| serde_json::from_str(v).ok());
    Ok(SessionMaterial {
        token,
        provider: snapshot
            .get("oauth:active_provider")
            .cloned()
            .unwrap_or_else(|| "unknown".into()),
        user_info,
    })
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Account {
    pub id: String,
    pub provider: String,
    pub display_name: String,
    pub sub: String,
    pub jwt_exp: i64,
    pub snapshot: BTreeMap<String, String>,
    pub updated_at: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Vault {
    pub accounts: BTreeMap<String, Account>,
    pub current: Option<String>,
}

pub struct VaultStore {
    pub vault: Vault,
    pub path: PathBuf,
    /// 持有句柄用于 persist 写加密存储（AndroidKeyStore AES-GCM，R8）。
    /// 桌面/测试为 None → 明文文件（沙箱内，仅开发用途）。
    pub app: Option<tauri::AppHandle<tauri::Wry>>,
}

impl VaultStore {
    /// 从指定路径加载明文文件（仅供桌面路径与测试；应用入口走 `load_store`）。
    pub fn load_at(path: PathBuf) -> Result<Self, String> {
        let vault = std::fs::read_to_string(&path)
            .ok()
            .and_then(|raw| serde_json::from_str::<Vault>(&raw).ok())
            .unwrap_or_default();
        Ok(Self {
            vault,
            path,
            app: None,
        })
    }

    /// 应用入口加载（R8）：移动端优先读 AndroidKeyStore AES-GCM 加密文件；
    /// 无加密文件但有明文 legacy（升级安装场景）时自动迁移——立即写加密并删明文。
    pub fn load_store(app: &tauri::AppHandle<tauri::Wry>, path: PathBuf) -> Result<Self, String> {
        #[cfg(mobile)]
        if let Some(content) = secure_read(app, &path) {
            let vault = serde_json::from_str::<Vault>(&content)
                .map_err(|e| format!("VAULT_ENCRYPTED_PARSE: {e}"))?;
            return Ok(Self {
                vault,
                path,
                app: Some(app.clone()),
            });
        }
        let mut store = Self::load_at(path)?;
        store.app = Some(app.clone());
        #[cfg(mobile)]
        {
            // 明文 legacy 迁移：有账号才需要；加密写成功后删明文（宁可迁移失败回落明文，不丢凭据）
            if !store.vault.accounts.is_empty() {
                let raw = serde_json::to_string(&store.vault).map_err(|e| e.to_string())?;
                if secure_write(app, &store.path, &raw) {
                    let _ = std::fs::remove_file(&store.path);
                }
            }
        }
        Ok(store)
    }

    pub fn persist(&self) -> Result<(), String> {
        let raw = serde_json::to_string(&self.vault).map_err(|e| e.to_string())?;
        // 移动端：写安全加密存储（Android=Keystore AES-GCM 经 Kotlin；iOS=钥匙串密钥经
        // Rust AES-GCM——R8 收口，04 验收记录的后续项）；加密写失败（插件未就绪等）
        // 回落明文文件——宁可明文也不丢凭据。
        #[cfg(mobile)]
        if let Some(handle) = &self.app
            && secure_write(handle, &self.path, &raw)
        {
            // 升级迁移清理：Android 的密文落在 Kotlin 目录、明文在此处删除；
            // iOS 密文直接覆写同路径（remove 无文件时为无操作）。
            let _ = std::fs::remove_file(&self.path);
            return Ok(());
        }
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::write(&self.path, raw).map_err(|e| e.to_string())
    }

    pub fn upsert_from_snapshot(&mut self, snapshot: &BTreeMap<String, String>) -> Result<Option<Account>, String> {
        let material = session_material(snapshot)?;
        let claims = jwt_claims(&material.token).ok_or("BAD_JWT")?;
        let sub = claims.sub.ok_or("JWT_NO_SUB")?;
        let provider = if material.provider.is_empty() {
            "unknown".to_string()
        } else {
            material.provider
        };
        let id = fnv1a(&format!("{sub}|{provider}"));
        let account = Account {
            id: id.clone(),
            provider: provider.clone(),
            display_name: display_name_from(material.user_info.as_ref(), &sub),
            sub,
            jwt_exp: claims.exp.unwrap_or(0),
            snapshot: snapshot.clone(),
            updated_at: now(),
        };
        let is_new = !self.vault.accounts.contains_key(&id);
        self.vault.accounts.insert(id.clone(), account.clone());
        // 当前槽位以页面真实会话为准：捕获到的账号即页面当前账号（R2）。
        self.vault.current = Some(id);
        self.persist()?;
        Ok(if is_new { Some(account) } else { None })
    }

    pub fn remove(&mut self, id: &str) -> Result<bool, String> {
        let existed = self.vault.accounts.remove(id).is_some();
        if existed {
            if self.vault.current.as_deref() == Some(id) {
                self.vault.current = None;
            }
            self.persist()?;
        }
        Ok(existed)
    }
}

struct JwtClaims {
    sub: Option<String>,
    exp: Option<i64>,
}

fn jwt_claims(token: &str) -> Option<JwtClaims> {
    let payload_b64 = token.split('.').nth(1)?;
    let bytes = base64_url_decode(payload_b64)?;
    let value: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    Some(JwtClaims {
        sub: value
            .get("sub")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .or_else(|| {
                value
                    .get("user_id")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
            }),
        exp: value.get("exp").and_then(|v| v.as_i64()),
    })
}

fn base64_url_decode(input: &str) -> Option<Vec<u8>> {
    use base64::Engine as _;
    base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(input.trim())
        .ok()
}

fn fnv1a(s: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in s.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// 用户资料显示名。blob 内 userInfo 已归一为 {id, username, displayName}；
/// 旧布局 `oauth:<provider>:user_info` 为渠道原始字段（name/email/…）。
fn display_name_from(user_info: Option<&serde_json::Value>, sub: &str) -> String {
    if let Some(value) = user_info {
        for field in ["displayName", "name", "nickname", "user_name", "username", "email"] {
            if let Some(name) = value.get(field).and_then(|v| v.as_str()) {
                let trimmed = name.trim();
                if !trimmed.is_empty() {
                    return trimmed.to_string();
                }
            }
        }
    }
    // 按字符截断（sub 可能含多字节字符，按字节切片会 panic）
    let head: String = sub.chars().take(6).collect();
    format!("账号 {head}")
}

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

// ---------- 槽位脚本（R2/R3）----------

pub fn clear_slot_script() -> String {
    "(function(){const ks=[];for(let i=0;i<localStorage.length;i++){const k=localStorage.key(i);if(k==='zcodejwttoken'||(k.indexOf('oauth:')===0&&k!=='oauth_pending_logins'))ks.push(k);}ks.forEach(k=>localStorage.removeItem(k));})()".into()
}

pub fn apply_slot_script(snapshot: &BTreeMap<String, String>) -> String {
    let mut script = String::from("(function(){const ks=[];for(let i=0;i<localStorage.length;i++){const k=localStorage.key(i);if(k==='zcodejwttoken'||(k.indexOf('oauth:')===0&&k!=='oauth_pending_logins'))ks.push(k);}ks.forEach(k=>localStorage.removeItem(k));");
    for (key, value) in snapshot {
        if !is_slot_key(key) {
            continue;
        }
        let key_json = serde_json::to_string(key).unwrap_or_default();
        let value_json = serde_json::to_string(value).unwrap_or_default();
        script.push_str(&format!(
            "localStorage.setItem({key_json}, {value_json});"
        ));
    }
    script.push_str("})()");
    script
}

pub fn capture_script() -> String {
    // 只在有会话时上报：新契约的 `oauth:browser_session` blob 或旧契约的独立 `zcodejwttoken`
    // 任一存在即可；键集合全量（R3），oauth_pending_logins 除外。
    "(function(){const snap={};for(let i=0;i<localStorage.length;i++){const k=localStorage.key(i);if(k==='zcodejwttoken'||(k.indexOf('oauth:')===0&&k!=='oauth_pending_logins'))snap[k]=localStorage.getItem(k);}const has=!!((snap['zcodejwttoken']||'').trim()||(snap['oauth:browser_session']||'').trim());if(has){window.__TAURI_INTERNALS__.invoke('vault_capture',{snapshot:snap});}})()".into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot_with(jwt: &str, provider: &str) -> BTreeMap<String, String> {
        let mut snap = BTreeMap::new();
        snap.insert(SLOT_TOKEN_KEY.to_string(), jwt.to_string());
        snap.insert("oauth:active_provider".to_string(), provider.to_string());
        snap
    }

    /// 与上游 web 同构的测试 JWT（payload: sub/exp），HS256 签名占位。
    fn fake_jwt(sub: &str, exp: i64) -> String {
        use base64::Engine as _;
        let enc = |part: &str| {
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(part)
        };
        format!(
            "{}.{}.c2ln",
            enc(r#"{"alg":"HS256","typ":"JWT"}"#),
            enc(&format!(r#"{{"sub":"{sub}","exp":{exp}}}"#))
        )
    }

    #[test]
    fn upsert_creates_account_and_sets_current() {
        let mut store = VaultStore {
            vault: Vault::default(),
            path: PathBuf::from("/tmp/should-not-write-vault-test.json"),
            app: None,
        };
        let snap = snapshot_with(&fake_jwt("user-1", 1_900_000_000), "zai");
        let created = store.upsert_from_snapshot(&snap).unwrap();
        assert!(created.is_some());
        let id = store.vault.current.clone().unwrap();
        let account = &store.vault.accounts[&id];
        assert_eq!(account.provider, "zai");
        assert_eq!(account.sub, "user-1");
        assert_eq!(account.jwt_exp, 1_900_000_000);
    }

    #[test]
    fn same_identity_dedupes_across_captures() {
        let mut store = VaultStore {
            vault: Vault::default(),
            path: PathBuf::from("/tmp/should-not-write-vault-test.json"),
            app: None,
        };
        let snap = snapshot_with(&fake_jwt("user-1", 1_900_000_000), "zai");
        store.upsert_from_snapshot(&snap).unwrap();
        store.upsert_from_snapshot(&snap).unwrap();
        assert_eq!(store.vault.accounts.len(), 1);
    }

    #[test]
    fn different_provider_creates_second_account() {
        let mut store = VaultStore {
            vault: Vault::default(),
            path: PathBuf::from("/tmp/should-not-write-vault-test.json"),
            app: None,
        };
        store
            .upsert_from_snapshot(&snapshot_with(&fake_jwt("user-1", 1_900_000_000), "zai"))
            .unwrap();
        store
            .upsert_from_snapshot(&snapshot_with(&fake_jwt("user-1", 1_900_000_000), "bigmodel"))
            .unwrap();
        assert_eq!(store.vault.accounts.len(), 2);
    }

    #[test]
    fn snapshot_without_jwt_is_rejected() {
        let mut store = VaultStore {
            vault: Vault::default(),
            path: PathBuf::from("/tmp/should-not-write-vault-test.json"),
            app: None,
        };
        let mut snap = snapshot_with(&fake_jwt("u", 1), "zai");
        snap.remove(SLOT_TOKEN_KEY);
        assert_eq!(
            store.upsert_from_snapshot(&snap).unwrap_err(),
            "NO_JWT"
        );
    }

    #[test]
    fn apply_script_writes_all_slot_entries_and_excludes_pending() {
        let mut snap = snapshot_with("jwt-token-1", "zai");
        snap.insert("oauth:zai:user_info".to_string(), r#"{"name":"李进"}"#.to_string());
        snap.insert("oauth_pending_logins".to_string(), "[]".to_string());
        let script = apply_slot_script(&snap);
        assert!(script.contains("\"jwt-token-1\""));
        assert!(script.contains("李进"));
        // 只写入 3 个槽位键（token / active_provider / user_info），pending_logins 不入槽位
        assert_eq!(script.matches("localStorage.setItem").count(), 3);
    }

    #[test]
    fn capture_script_targets_vault_command() {
        let script = capture_script();
        assert!(script.contains("vault_capture"));
        assert!(script.contains("oauth_pending_logins"));
        // 新契约：blob 存在即上报（旧版只认独立 zcodejwttoken → 保险箱恒为空）
        assert!(script.contains("oauth:browser_session"));
    }

    /// 上游 3.18+ 的主会话布局：只有 `oauth:browser_session` blob，没有独立 `zcodejwttoken`。
    fn primary_session_snapshot(sub: &str, exp: i64, provider: &str, display_name: &str) -> BTreeMap<String, String> {
        let mut snap = BTreeMap::new();
        let session = serde_json::json!({
            "version": 1,
            "provider": provider,
            "userInfo": { "id": sub, "username": display_name, "displayName": display_name },
            "zcodeJwtToken": fake_jwt(sub, exp),
            "revision": "r1",
        });
        snap.insert(BROWSER_SESSION_KEY.to_string(), session.to_string());
        snap
    }

    #[test]
    fn upsert_reads_primary_session_blob() {
        let mut store = VaultStore {
            vault: Vault::default(),
            path: PathBuf::from("/tmp/should-not-write-vault-test.json"),
            app: None,
        };
        let snap = primary_session_snapshot("user-9", 1_900_000_000, "zai", "李靖");
        let created = store.upsert_from_snapshot(&snap).unwrap();
        assert!(created.is_some());
        let id = store.vault.current.clone().unwrap();
        let account = &store.vault.accounts[&id];
        assert_eq!(account.provider, "zai");
        assert_eq!(account.sub, "user-9");
        assert_eq!(account.display_name, "李靖");
        assert_eq!(account.jwt_exp, 1_900_000_000);
        // id 派生与旧布局一致（同 sub|provider 归并为同一账号），升级后不重复
        assert_eq!(id, fnv1a("user-9|zai"));
    }

    #[test]
    fn primary_session_blob_wins_over_stale_legacy_keys() {
        let mut store = VaultStore {
            vault: Vault::default(),
            path: PathBuf::from("/tmp/should-not-write-vault-test.json"),
            app: None,
        };
        // 页面同时残留旧键（另一个账号）时，以 blob 为准
        let mut snap = primary_session_snapshot("user-new", 1_900_000_000, "bigmodel", "乙");
        snap.insert(SLOT_TOKEN_KEY.into(), fake_jwt("user-old", 1_900_000_000));
        snap.insert("oauth:active_provider".into(), "zai".into());
        store.upsert_from_snapshot(&snap).unwrap();
        assert_eq!(store.vault.accounts.len(), 1);
        let account = &store.vault.accounts[&fnv1a("user-new|bigmodel")];
        assert_eq!(account.sub, "user-new");
        assert_eq!(account.display_name, "乙");
    }

    #[test]
    fn corrupt_blob_falls_back_to_legacy_layout() {
        let mut store = VaultStore {
            vault: Vault::default(),
            path: PathBuf::from("/tmp/should-not-write-vault-test.json"),
            app: None,
        };
        let mut snap = snapshot_with(&fake_jwt("user-1", 1_900_000_000), "zai");
        snap.insert(BROWSER_SESSION_KEY.into(), "{not json".into());
        store.upsert_from_snapshot(&snap).unwrap();
        assert_eq!(store.vault.accounts.len(), 1);
        assert_eq!(store.vault.accounts[&fnv1a("user-1|zai")].sub, "user-1");
    }

    #[test]
    fn display_name_fallback_is_char_safe() {
        let store = VaultStore {
            vault: Vault::default(),
            path: PathBuf::from("/tmp/should-not-write-vault-test.json"),
            app: None,
        };
        // 没有任何用户资料、sub 为多字节：不得 panic（旧实现按字节切片会 panic）
        let snap = primary_session_snapshot("用户编号一二三四五六七", 1_900_000_000, "zai", "");
        let mut store = store;
        let account = store.upsert_from_snapshot(&snap).unwrap().unwrap();
        assert_eq!(account.display_name, "账号 用户编号一二");
    }

    #[test]
    fn remove_clears_current_pointer() {
        let mut store = VaultStore {
            vault: Vault::default(),
            path: PathBuf::from("/tmp/should-not-write-vault-test.json"),
            app: None,
        };
        store
            .upsert_from_snapshot(&snapshot_with(&fake_jwt("user-1", 1_900_000_000), "zai"))
            .unwrap();
        let id = store.vault.current.clone().unwrap();
        assert!(store.remove(&id).unwrap());
        assert!(store.vault.current.is_none());
        assert!(!store.remove(&id).unwrap());
    }
}
