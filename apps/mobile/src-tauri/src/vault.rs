//! ZenCode 多账号保险箱（R2/R3/R8）：
//! - 唯一 owner：Rust 保险箱（app 私有目录 vault.json；Keystore 加密为 M3 后续项，见 04 验收记录）
//! - 槽位 = `zcodejwttoken` + 全部 `oauth:*` 的全量快照，`oauth_pending_logins` 除外
//! - 捕获：远控页 on_page_load 后 eval capture_script，页面经 vault_capture 上报
//! - 应用/清空：launcher 触发状态机，在远控 origin 上 eval 后再二次导航

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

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

fn is_slot_key(key: &str) -> bool {
    key == SLOT_TOKEN_KEY || (key.starts_with(SLOT_PREFIX) && key != SLOT_EXCLUDED)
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
}

impl VaultStore {
    /// 惰性定位 app_data_dir（M0 教训：setup/Resumed 阶段不可用，命令期才取）。
    pub fn load(app: &impl tauri::Manager<tauri::Wry>) -> Result<Self, String> {
        let dir = app
            .path()
            .app_data_dir()
            .map_err(|e| format!("app_data_dir unavailable: {e}"))?;
        let path = dir.join("vault.json");
        let vault = std::fs::read_to_string(&path)
            .ok()
            .and_then(|raw| serde_json::from_str::<Vault>(&raw).ok())
            .unwrap_or_default();
        Ok(Self { vault, path })
    }

    pub fn persist(&self) -> Result<(), String> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let raw = serde_json::to_string(&self.vault).map_err(|e| e.to_string())?;
        std::fs::write(&self.path, raw).map_err(|e| e.to_string())
    }

    pub fn upsert_from_snapshot(&mut self, snapshot: &BTreeMap<String, String>) -> Result<Option<Account>, String> {
        let token = snapshot
            .get(SLOT_TOKEN_KEY)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .ok_or("NO_JWT")?;
        let claims = jwt_claims(&token).ok_or("BAD_JWT")?;
        let sub = claims.sub.ok_or("JWT_NO_SUB")?;
        let provider = snapshot
            .get("oauth:active_provider")
            .cloned()
            .unwrap_or_else(|| "unknown".into());
        let id = fnv1a(&format!("{sub}|{provider}"));
        let account = Account {
            id: id.clone(),
            provider: provider.clone(),
            display_name: display_name_from(snapshot, &sub),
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

fn display_name_from(snapshot: &BTreeMap<String, String>, sub: &str) -> String {
    for key in snapshot.keys() {
        if key.ends_with(":user_info")
            && let Ok(value) = serde_json::from_str::<serde_json::Value>(snapshot.get(key).unwrap()) {
                for field in ["name", "nickname", "user_name", "username", "email"] {
                    if let Some(name) = value.get(field).and_then(|v| v.as_str()) {
                        let trimmed = name.trim();
                        if !trimmed.is_empty() {
                            return trimmed.to_string();
                        }
                    }
                }
            }
    }
    format!("账号 {}", &sub[..sub.len().min(6)])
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
    // 只在有 JWT 时上报；键集合全量（R3），oauth_pending_logins 除外。
    "(function(){const snap={};let has=false;for(let i=0;i<localStorage.length;i++){const k=localStorage.key(i);if(k==='zcodejwttoken'||(k.indexOf('oauth:')===0&&k!=='oauth_pending_logins')){snap[k]=localStorage.getItem(k);if(k==='zcodejwttoken'&&localStorage.getItem(k))has=true;}}if(has){window.__TAURI_INTERNALS__.invoke('vault_capture',{snapshot:snap});}})()".into()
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
    }

    #[test]
    fn remove_clears_current_pointer() {
        let mut store = VaultStore {
            vault: Vault::default(),
            path: PathBuf::from("/tmp/should-not-write-vault-test.json"),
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
