//! 控制台敏感设置（邮件密码 / API Key、OAuth 客户端密钥）的对称加密。
//!
//! 密文格式为 `v1:<nonce>:<ciphertext>`，密钥来自 `MAIL_SETTINGS_KEY`
//! （32 字节 base64）。没有密钥时拒绝保存或读取，绝不把明文写入数据库。

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use chacha20poly1305::{
    aead::{Aead, KeyInit, OsRng},
    XChaCha20Poly1305, XNonce,
};
use rand::RngCore;

use crate::error::{ApiError, ApiResult};

/// 加密一个密钥字段。没有密钥时直接报错，避免把明文写进库。
pub fn encrypt(value: &str, key: Option<&[u8; 32]>) -> ApiResult<String> {
    let key = key.ok_or_else(|| {
        ApiError::bad_request("服务器未配置 MAIL_SETTINGS_KEY，无法保存密钥；请先联系管理员")
    })?;
    let cipher = XChaCha20Poly1305::new(key.into());
    let mut nonce_bytes = [0u8; 24];
    OsRng.fill_bytes(&mut nonce_bytes);
    let nonce = XNonce::from_slice(&nonce_bytes);
    let ciphertext = cipher
        .encrypt(nonce, value.as_bytes())
        .map_err(|_| ApiError::internal("密钥加密失败"))?;
    Ok(format!(
        "v1:{}:{}",
        B64.encode(nonce_bytes),
        B64.encode(ciphertext)
    ))
}

/// 解密一个密钥字段；密文损坏或密钥不匹配时返回 500，不泄露底层错误细节。
pub fn decrypt(value: &str, key: Option<&[u8; 32]>) -> ApiResult<String> {
    let key =
        key.ok_or_else(|| ApiError::unavailable("服务器未配置 MAIL_SETTINGS_KEY，无法读取密钥"))?;
    let mut parts = value.splitn(3, ':');
    let version = parts.next().unwrap_or("");
    let nonce_b64 = parts.next().unwrap_or("");
    let cipher_b64 = parts.next().unwrap_or("");
    if version != "v1" {
        return Err(ApiError::internal("不支持的密钥密文版本"));
    }
    let nonce_bytes = B64
        .decode(nonce_b64)
        .map_err(|_| ApiError::internal("密钥格式错误"))?;
    if nonce_bytes.len() != 24 {
        return Err(ApiError::internal("密钥格式错误"));
    }
    let ciphertext = B64
        .decode(cipher_b64)
        .map_err(|_| ApiError::internal("密钥格式错误"))?;
    let nonce = XNonce::from_slice(&nonce_bytes);
    let cipher = XChaCha20Poly1305::new(key.into());
    let plain = cipher
        .decrypt(nonce, ciphertext.as_ref())
        .map_err(|_| ApiError::internal("密钥解密失败，请检查 MAIL_SETTINGS_KEY"))?;
    String::from_utf8(plain).map_err(|_| ApiError::internal("密钥不是合法 UTF-8"))
}

/// 解析 `MAIL_SETTINGS_KEY`（32 字节 base64）。
pub fn parse_key(raw: Option<String>) -> anyhow::Result<Option<[u8; 32]>> {
    let Some(raw) = raw else { return Ok(None) };
    let raw = raw.trim();
    if raw.is_empty() {
        return Ok(None);
    }
    let bytes = B64
        .decode(raw)
        .map_err(|_| anyhow::anyhow!("MAIL_SETTINGS_KEY 不是合法的 base64"))?;
    let arr: [u8; 32] = bytes.try_into().map_err(|v: Vec<u8>| {
        anyhow::anyhow!(
            "MAIL_SETTINGS_KEY 解码后应为 32 字节，实际为 {} 字节",
            v.len()
        )
    })?;
    Ok(Some(arr))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encrypts_and_decrypts_round_trip() {
        let key = [7u8; 32];
        let encrypted = encrypt("client-secret", Some(&key)).unwrap();
        assert!(encrypted.starts_with("v1:"));
        assert!(!encrypted.contains("client-secret"));
        assert_eq!(decrypt(&encrypted, Some(&key)).unwrap(), "client-secret");
        assert!(decrypt(&encrypted, Some(&[8u8; 32])).is_err());
    }

    #[test]
    fn malformed_ciphertext_is_rejected_without_panicking() {
        let key = [7u8; 32];
        assert!(decrypt("v1:AA==:AA==", Some(&key)).is_err());
        assert!(decrypt("v2:AA==:AA==", Some(&key)).is_err());
        assert!(decrypt("v1:!!!:!!!", Some(&key)).is_err());
    }

    #[test]
    fn missing_key_fails_closed() {
        assert!(encrypt("secret", None).is_err());
        assert!(decrypt("v1:aa:bb", None).is_err());
    }
}
