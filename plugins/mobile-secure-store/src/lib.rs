//! ZenCode 保险箱静态加密门面（R8：凭据不经过前端、不落明文）。
//! - Android：AndroidKeyStore AES-256-GCM（密钥不可导出），Kotlin 插件读写密文文件，
//!   Rust 经 run_mobile_plugin 直调（不经 JS/ACL）。
//! - iOS：密钥存钥匙串（Generic Password，security-framework），Rust 侧 AES-256-GCM
//!   加解密，密文直接落 vault 路径（覆写明文）。
//! - 平台不可用/失败：回落明文文件（宁可明文也不丢凭据）。
//! 桌面 target 下本 crate 为空（vault 桌面/测试路径为明文文件）。
//! 应用私有插件：不走泛型 Runtime，直接绑定 Wry。
#![cfg(mobile)]

use std::path::Path;
use tauri::plugin::Builder;
#[cfg(target_os = "android")]
use tauri::plugin::PluginHandle;
#[cfg(target_os = "android")]
use serde::{Deserialize, Serialize};
use tauri::Wry;
use tauri::Manager;

#[cfg(target_os = "android")]
const PLUGIN_IDENTIFIER: &str = "dev.zencode.mobile.securestore";

#[cfg(target_os = "android")]
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FileArgs<'a> {
    name: &'a str,
    content: &'a str,
}

#[cfg(target_os = "android")]
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReadResponse {
    #[serde(default)]
    content: Option<String>,
}

enum Inner {
    #[cfg(target_os = "android")]
    Android { plugin_handle: PluginHandle<Wry> },
    #[cfg(target_os = "ios")]
    Keychain { key: [u8; 32] },
    /// 平台安全存储不可用（初始化失败等）：读写均为无操作，调用方回落明文。
    /// 仅 iOS 钥匙串初始化失败时构造（Android 恒为 KeyStore 路径）。
    #[cfg_attr(not(target_os = "ios"), allow(dead_code))]
    Plain,
}

/// 平台安全加密的文件读写门面。
pub struct SecureStore {
    inner: Inner,
}

/// 密文容器格式：[len: u16 BE][nonce/iv][ciphertext(含 GCM tag)]，两侧平台一致。
#[cfg(target_os = "ios")]
fn read_container(bytes: &[u8]) -> Result<(Vec<u8>, Vec<u8>), String> {
    if bytes.len() < 2 {
        return Err("ciphertext too short".into());
    }
    let len = ((bytes[0] as u16) << 8) | (bytes[1] as u16);
    if bytes.len() < 2 + len as usize {
        return Err("ciphertext iv truncated".into());
    }
    let nonce = bytes[2..2 + len as usize].to_vec();
    let ct = bytes[2 + len as usize..].to_vec();
    Ok((nonce, ct))
}

#[cfg(target_os = "ios")]
fn write_container(nonce: &[u8], ct: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(2 + nonce.len() + ct.len());
    out.push(((nonce.len() as u16) >> 8) as u8);
    out.push((nonce.len() & 0xFF) as u8);
    out.extend_from_slice(nonce);
    out.extend_from_slice(ct);
    out
}

impl SecureStore {
    /// 读密文文件并解密；文件不存在/平台不可用返回 None（调用方走明文 legacy 迁移）。
    pub fn read_file(&self, #[cfg_attr(target_os = "android", allow(unused_variables))] path: &Path, #[cfg_attr(target_os = "ios", allow(unused_variables))] name: &str) -> Result<Option<String>, String> {
        match &self.inner {
            #[cfg(target_os = "android")]
            Inner::Android { plugin_handle } => Ok(plugin_handle
                .run_mobile_plugin::<ReadResponse>(
                    "secureRead",
                    FileArgs {
                        name,
                        content: "",
                    },
                )
                .map_err(|e| e.to_string())?
                .content),
            #[cfg(target_os = "ios")]
            Inner::Keychain { key } => {
                if !path.exists() {
                    return Ok(None);
                }
                let (nonce, ct) = read_container(&std::fs::read(path).map_err(|e| e.to_string())?)?;
                Ok(Some(ios_decrypt(key, &nonce, &ct)?))
            }
            Inner::Plain => Ok(None),
        }
    }

    /// 加密并写文件。Android：Kotlin 侧落 filesDir/secure/<name>（path 仅用于迁移清理）。
    /// iOS：密文直接覆写 path（同一文件明文/密文互换，迁移语义一致）。
    pub fn write_file(&self, #[cfg_attr(target_os = "android", allow(unused_variables))] path: &Path, #[cfg_attr(target_os = "ios", allow(unused_variables))] name: &str, content: &str) -> Result<(), String> {
        match &self.inner {
            #[cfg(target_os = "android")]
            Inner::Android { plugin_handle } => plugin_handle
                .run_mobile_plugin::<()>(
                    "secureWrite",
                    FileArgs { name, content },
                )
                .map_err(|e| e.to_string()),
            #[cfg(target_os = "ios")]
            Inner::Keychain { key } => {
                let container = ios_encrypt(key, content)?;
                std::fs::write(path, container).map_err(|e| e.to_string())
            }
            Inner::Plain => Err("secure store unavailable".into()),
        }
    }
}

/// iOS AES-256-GCM 加密：随机 nonce，返回 [len u16 BE][nonce][ct+tag] 容器。
#[cfg(target_os = "ios")]
fn ios_encrypt(key: &[u8; 32], plaintext: &str) -> Result<Vec<u8>, String> {
    use aes_gcm::aead::generic_array::GenericArray;
    use aes_gcm::aead::{Aead, AeadCore, KeyInit, OsRng};
    use aes_gcm::Aes256Gcm;

    let cipher = Aes256Gcm::new(GenericArray::from_slice(key));
    let nonce = Aes256Gcm::generate_nonce(&mut OsRng);
    let ct = cipher
        .encrypt(&nonce, plaintext.as_bytes())
        .map_err(|e| format!("aes-gcm encrypt: {e}"))?;
    Ok(write_container(&nonce, &ct))
}

/// iOS AES-256-GCM 解密。
#[cfg(target_os = "ios")]
fn ios_decrypt(key: &[u8; 32], nonce: &[u8], ct: &[u8]) -> Result<String, String> {
    use aes_gcm::aead::generic_array::GenericArray;
    use aes_gcm::aead::{Aead, KeyInit};
    use aes_gcm::Aes256Gcm;

    let cipher = Aes256Gcm::new(GenericArray::from_slice(key));
    let pt = cipher
        .decrypt(GenericArray::from_slice(nonce), ct)
        .map_err(|e| format!("aes-gcm decrypt: {e}"))?;
    String::from_utf8(pt).map_err(|e| format!("aes-gcm utf8: {e}"))
}

/// 应用私有插件：绑定 Wry（SecureStore 持有具体 PluginHandle<Wry>，不随运行时泛化）。
    pub fn init() -> tauri::plugin::TauriPlugin<Wry> {
    Builder::new("mobile-secure-store")
        .setup(|_app, #[cfg_attr(target_os = "ios", allow(unused_variables))] api| {
            #[cfg(target_os = "android")]
            {
                let handle =
                    api.register_android_plugin(PLUGIN_IDENTIFIER, "SecureStorePlugin")?;
                _app.manage(SecureStore {
                    inner: Inner::Android {
                        plugin_handle: handle,
                    },
                });
            }
            #[cfg(target_os = "ios")]
            {
                // 钥匙串初始化失败不阻断启动：回落 Plain（明文文件）并记录
                let inner = match ios_key::load_or_create() {
                    Ok(key) => Inner::Keychain { key },
                    Err(e) => {
                        eprintln!("[secure-store] keychain init failed, falling back to plain: {e}");
                        Inner::Plain
                    }
                };
                _app.manage(SecureStore { inner });
            }
            Ok(())
        })
        .build()
}

#[cfg(target_os = "ios")]
mod ios_key {
    use security_framework::passwords;

    pub const SERVICE: &str = "dev.zencode.mobile.securestore";
    pub const ACCOUNT: &str = "vault-aes-256";

    /// 钥匙串取 32 字节保险箱密钥；不存在则生成并写入（随机生成后仅存钥匙串）。
    pub fn load_or_create() -> Result<[u8; 32], String> {
        match passwords::get_generic_password(SERVICE, ACCOUNT) {
            Ok(bytes) => {
                if bytes.len() != 32 {
                    return Err(format!("keychain key size unexpected: {}", bytes.len()));
                }
                let mut key = [0u8; 32];
                key.copy_from_slice(&bytes);
                Ok(key)
            }
            Err(_) => {
                use aes_gcm::aead::OsRng;
                use aes_gcm::aead::rand_core::RngCore;
                let mut key = [0u8; 32];
                OsRng.fill_bytes(&mut key);
                passwords::set_generic_password(SERVICE, ACCOUNT, &key)
                    .map_err(|e| format!("keychain write: {e}"))?;
                Ok(key)
            }
        }
    }
}
