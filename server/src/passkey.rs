//! WebAuthn（通行密钥）依赖方核心逻辑，纯 Rust 实现，不依赖 OpenSSL。
//!
//! 支持：
//! - 注册时解析 attestationObject（仅接受 attestation = none），校验 rpIdHash、clientData
//!   与凭证 ID 一致性
//! - 认证时校验 authenticatorData + clientDataJSON 签名（ES256 / RS256 / EdDSA-Ed25519）
//! - 注册与认证都要求用户在场（UP）和用户验证（UV），即 PIN / 指纹 / 面容
//!
//! 参考规范：W3C Web Authentication Level 2。
//! 算法兼容矩阵与安全审计结论见 `docs/webauthn.md`。

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use ciborium::value::Value as Cbor;
use ed25519_dalek::{Signature as Ed25519Signature, VerifyingKey as Ed25519Key};
use p256::ecdsa::signature::Verifier as _;
use p256::ecdsa::{Signature as P256Signature, VerifyingKey as P256Key};
use rand::RngCore;
use rsa::pkcs1v15::{Signature as RsaSignature, VerifyingKey as RsaKey};
use rsa::{BoxedUint, PublicKey as RsaPublicKey};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::error::{ApiError, ApiResult};

pub const FLAG_UP: u8 = 0x01;
pub const FLAG_UV: u8 = 0x04;
/// 凭证是否允许备份（可同步到云端）。WebAuthn L3 的 BE 标志。
pub const FLAG_BE: u8 = 0x08;
/// 凭证当前是否已备份。WebAuthn L3 的 BS 标志；BS 为 1 时 BE 必须为 1。
pub const FLAG_BS: u8 = 0x10;
pub const FLAG_AT: u8 = 0x40;

/// COSE 算法标识：ECDSA P-256 + SHA-256。
pub const ALG_ES256: i64 = -7;
/// COSE 算法标识：RSASSA-PKCS1-v1_5 + SHA-256。
pub const ALG_RS256: i64 = -257;
/// COSE 算法标识：EdDSA（Ed25519）。
pub const ALG_EDDSA: i64 = -8;

/// RSA 公钥位数边界：过小不安全，过大用于限制验签开销与存储占用。
const RSA_MIN_BITS: usize = 2048;
const RSA_MAX_BITS: usize = 8192;

/// 生成新的随机挑战（32 字节，base64url 无填充）。
pub fn new_challenge() -> String {
    let mut buf = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut buf);
    URL_SAFE_NO_PAD.encode(buf)
}

pub fn b64url(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

fn b64url_decode(input: &str) -> ApiResult<Vec<u8>> {
    URL_SAFE_NO_PAD
        .decode(input.trim_end_matches('='))
        .map_err(|e| ApiError::bad_request(format!("base64url 解码失败：{e}")))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientData {
    #[serde(rename = "type")]
    pub type_field: String,
    pub challenge: String,
    pub origin: String,
    /// 默认 false；为 true 表示在跨源 iframe 中发起的仪式，本站不支持。
    #[serde(default)]
    pub cross_origin: bool,
    /// 跨源 iframe 场景下顶层页面来源；若出现也必须命中允许来源。
    #[serde(default)]
    pub top_origin: Option<String>,
}

/// 从 `response.clientDataJSON` 解析并校验 type / challenge / origin。
fn verify_client_data(
    client_data_b64: &str,
    expected_type: &str,
    expected_challenge: &str,
    allowed_origins: &[String],
) -> ApiResult<ClientData> {
    let raw = b64url_decode(client_data_b64)?;
    let data: ClientData = serde_json::from_slice(&raw)
        .map_err(|e| ApiError::bad_request(format!("clientDataJSON 解析失败：{e}")))?;

    if data.type_field != expected_type {
        return Err(ApiError::bad_request("凭证类型不匹配"));
    }
    if data.challenge != expected_challenge {
        return Err(ApiError::bad_request("挑战校验失败，请重试"));
    }
    if !allowed_origins.iter().any(|o| o == &data.origin) {
        return Err(ApiError::bad_request("来源不合法"));
    }
    if data.cross_origin {
        return Err(ApiError::bad_request("不支持跨源 WebAuthn 仪式"));
    }
    if let Some(top_origin) = &data.top_origin {
        if !allowed_origins.iter().any(|o| o == top_origin) {
            return Err(ApiError::bad_request("来源不合法"));
        }
    }
    Ok(data)
}

/// 解析认证器数据。
struct AuthData<'a> {
    rp_id_hash: &'a [u8],
    flags: u8,
    sign_count: u32,
    aaguid: Option<[u8; 16]>,
    credential_id: Option<Vec<u8>>,
    cose_key: Option<Vec<u8>>,
    /// 参与签名的部分：rpIdHash | flags | signCount（注册时为整段，认证时不含扩展数据）
    raw: &'a [u8],
}

impl AuthData<'_> {
    /// 认证器是否声明「凭证可被备份」（例如同步到 iCloud 钥匙串 / Google 密码管理器）。
    fn backup_eligible(&self) -> bool {
        self.flags & FLAG_BE != 0
    }

    /// 凭证当前是否已经备份。规范要求 BS=1 时 BE 必须为 1，这里按「两者都置位」判定。
    fn backup_state(&self) -> bool {
        self.flags & FLAG_BS != 0 && self.backup_eligible()
    }
}

fn parse_auth_data(bytes: &[u8]) -> ApiResult<AuthData<'_>> {
    if bytes.len() < 37 {
        return Err(ApiError::bad_request("authenticatorData 长度不合法"));
    }
    let rp_id_hash = &bytes[0..32];
    let flags = bytes[32];
    let sign_count = u32::from_be_bytes([bytes[33], bytes[34], bytes[35], bytes[36]]);

    if flags & FLAG_UP == 0 {
        return Err(ApiError::bad_request("缺少用户在场标志（UP）"));
    }
    if flags & FLAG_UV == 0 {
        return Err(ApiError::bad_request(
            "缺少用户验证标志（UV）：请使用 PIN、指纹或面容验证",
        ));
    }

    if flags & FLAG_AT != 0 {
        if bytes.len() < 55 {
            return Err(ApiError::bad_request("attestedCredentialData 不完整"));
        }
        let mut aaguid = [0u8; 16];
        aaguid.copy_from_slice(&bytes[37..53]);
        let cred_len = u16::from_be_bytes([bytes[53], bytes[54]]) as usize;
        let cred_start: usize = 55;
        let cred_end = cred_start
            .checked_add(cred_len)
            .filter(|end| *end <= bytes.len())
            .ok_or_else(|| ApiError::bad_request("凭证 ID 长度不合法"))?;
        let credential_id = bytes[cred_start..cred_end].to_vec();
        let mut cose = &bytes[cred_end..];
        // COSE key 是自描述 CBOR，这里读一个值即可确定边界。
        let value: Cbor = ciborium::de::from_reader(&mut cose)
            .map_err(|e| ApiError::bad_request(format!("COSE 公钥解析失败：{e}")))?;
        let mut encoded = Vec::new();
        ciborium::ser::into_writer(&value, &mut encoded)
            .map_err(|e| ApiError::internal(format!("COSE 公钥编码失败：{e}")))?;

        Ok(AuthData {
            rp_id_hash,
            flags,
            sign_count,
            aaguid: Some(aaguid),
            credential_id: Some(credential_id),
            cose_key: Some(encoded),
            raw: bytes,
        })
    } else {
        Ok(AuthData {
            rp_id_hash,
            flags,
            sign_count,
            aaguid: None,
            credential_id: None,
            cose_key: None,
            raw: bytes,
        })
    }
}

fn check_rp_id(hash: &[u8], rp_id: &str) -> ApiResult<()> {
    let expected = Sha256::digest(rp_id.as_bytes());
    if hash != expected.as_slice() {
        return Err(ApiError::bad_request("rpIdHash 与当前域名不匹配"));
    }
    Ok(())
}

// ------------------------------------------------------------------ COSE

/// 已持久化的公钥凭证。公钥以 COSE_Key 原始字节保存，不再做 base64/JSON 包裹。
#[derive(Debug, Clone)]
pub struct PublicKey {
    /// COSE_Key 原始 CBOR 字节（数据库里是 BYTEA）
    pub cose: Vec<u8>,
    /// COSE 算法标识，-7 = ES256，-257 = RS256，-8 = EdDSA（Ed25519）
    pub alg: i64,
}

fn map_int(map: &[(Cbor, Cbor)], key: i128) -> Option<&Cbor> {
    map.iter()
        .find(|(k, _)| matches!(k, Cbor::Integer(i) if i128::from(*i) == key))
        .map(|(_, v)| v)
}

fn as_int(v: &Cbor) -> Option<i128> {
    match v {
        Cbor::Integer(i) => Some(i128::from(*i)),
        _ => None,
    }
}

fn as_bytes(v: &Cbor) -> Option<Vec<u8>> {
    match v {
        Cbor::Bytes(b) => Some(b.clone()),
        _ => None,
    }
}

/// 解析 COSE 公钥的算法标识并做白名单检查。
fn cose_algorithm(cose: &Cbor) -> ApiResult<i64> {
    let map = match cose {
        Cbor::Map(m) => m,
        _ => return Err(ApiError::bad_request("COSE 公钥格式不正确")),
    };
    let alg = map_int(map, 3)
        .and_then(as_int)
        .ok_or_else(|| ApiError::bad_request("COSE 公钥缺少算法字段"))?;
    let alg = i64::try_from(alg).map_err(|_| ApiError::bad_request("COSE 公钥算法字段不合法"))?;
    match alg {
        ALG_ES256 | ALG_RS256 | ALG_EDDSA => Ok(alg),
        other => Err(ApiError::bad_request(format!(
            "暂不支持的签名算法：{other}"
        ))),
    }
}

/// 无符号大端整数的有效位数。
fn bit_len(bytes: &[u8]) -> usize {
    for (index, byte) in bytes.iter().enumerate() {
        if *byte != 0 {
            return (bytes.len() - index - 1) * 8 + (8 - byte.leading_zeros() as usize);
        }
    }
    0
}

/// 校验顶层凭证的 type / id / rawId 一致，返回 credential id 原始字节。
fn credential_id_bytes(credential: &serde_json::Value) -> ApiResult<Vec<u8>> {
    if credential.get("type").and_then(|v| v.as_str()) != Some("public-key") {
        return Err(ApiError::bad_request("凭证类型必须为 public-key"));
    }
    let id = credential
        .get("id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| ApiError::bad_request("凭证缺少 id"))?;
    let id_bytes = b64url_decode(id)?;
    if id_bytes.is_empty() {
        return Err(ApiError::bad_request("凭证 id 不能为空"));
    }
    if let Some(raw_id) = credential.get("rawId").and_then(|v| v.as_str()) {
        if b64url_decode(raw_id)? != id_bytes {
            return Err(ApiError::bad_request("凭证 id 与 rawId 不一致"));
        }
    }
    Ok(id_bytes)
}

/// 已通过结构校验的 COSE 公钥。
enum ParsedCoseKey {
    Es256(P256Key),
    Ed25519(Ed25519Key),
    Rs256(RsaKey<Sha256>),
}

/// 解析并校验 COSE 公钥结构；注册与断言验签共用，避免畸形公钥先入库再在登录时失败。
///
/// 返回 `(公钥自描述的算法, 解析结果)`。
fn parse_cose_public_key(cose_bytes: &[u8]) -> ApiResult<(i64, ParsedCoseKey)> {
    let cose: Cbor = ciborium::de::from_reader(cose_bytes)
        .map_err(|e| ApiError::bad_request(format!("COSE 公钥解析失败：{e}")))?;
    let map = match &cose {
        Cbor::Map(m) => m,
        _ => return Err(ApiError::bad_request("COSE 公钥格式不正确")),
    };
    let alg = cose_algorithm(&cose)?;

    match alg {
        ALG_ES256 => {
            // EC2 / P-256
            let kty = map_int(map, 1).and_then(as_int).unwrap_or(0);
            let crv = map_int(map, -1).and_then(as_int).unwrap_or(0);
            if kty != 2 || crv != 1 {
                return Err(ApiError::bad_request("公钥曲线不受支持"));
            }
            let x = map_int(map, -2)
                .and_then(as_bytes)
                .ok_or_else(|| ApiError::bad_request("公钥缺少 x 坐标"))?;
            let y = map_int(map, -3)
                .and_then(as_bytes)
                .ok_or_else(|| ApiError::bad_request("公钥缺少 y 坐标"))?;
            if x.len() != 32 || y.len() != 32 {
                return Err(ApiError::bad_request("公钥坐标长度不合法"));
            }
            let mut sec1 = Vec::with_capacity(65);
            sec1.push(0x04);
            sec1.extend_from_slice(&x);
            sec1.extend_from_slice(&y);
            let key =
                P256Key::from_sec1_bytes(&sec1).map_err(|_| ApiError::bad_request("公钥无效"))?;
            Ok((alg, ParsedCoseKey::Es256(key)))
        }
        ALG_EDDSA => {
            // OKP / Ed25519：kty=1, crv=6, x 为 32 字节压缩公钥
            let kty = map_int(map, 1).and_then(as_int).unwrap_or(0);
            let crv = map_int(map, -1).and_then(as_int).unwrap_or(0);
            if kty != 1 || crv != 6 {
                return Err(ApiError::bad_request("Ed25519 公钥格式不受支持"));
            }
            let x = map_int(map, -2)
                .and_then(as_bytes)
                .ok_or_else(|| ApiError::bad_request("公钥缺少 x 坐标"))?;
            let x: [u8; 32] = x
                .try_into()
                .map_err(|_| ApiError::bad_request("Ed25519 公钥长度不合法"))?;
            let key = Ed25519Key::from_bytes(&x).map_err(|_| ApiError::bad_request("公钥无效"))?;
            Ok((alg, ParsedCoseKey::Ed25519(key)))
        }
        ALG_RS256 => {
            let kty = map_int(map, 1).and_then(as_int).unwrap_or(0);
            if kty != 3 {
                return Err(ApiError::bad_request("RSA 公钥类型不合法"));
            }
            let n = map_int(map, -1)
                .and_then(as_bytes)
                .ok_or_else(|| ApiError::bad_request("公钥缺少模数"))?;
            let e = map_int(map, -2)
                .and_then(as_bytes)
                .ok_or_else(|| ApiError::bad_request("公钥缺少指数"))?;
            if n.len() > RSA_MAX_BITS / 8 {
                return Err(ApiError::bad_request("RSA 公钥过长"));
            }
            let n_bits = bit_len(&n);
            if !(RSA_MIN_BITS..=RSA_MAX_BITS).contains(&n_bits) {
                return Err(ApiError::bad_request(format!(
                    "RSA 公钥位数必须在 {RSA_MIN_BITS}~{RSA_MAX_BITS} 位之间"
                )));
            }
            if e.is_empty() || e.len() > 8 {
                return Err(ApiError::bad_request("RSA 公钥指数不合法"));
            }
            let mut e_bytes = [0u8; 8];
            e_bytes[8 - e.len()..].copy_from_slice(&e);
            let e_value = u64::from_be_bytes(e_bytes);
            if e_value < 3 || e_value % 2 == 0 {
                return Err(ApiError::bad_request("RSA 公钥指数不合法"));
            }
            let key = RsaPublicKey::new(
                BoxedUint::from_be_slice(&n, (n.len() * 8) as u32)
                    .map_err(|_| ApiError::bad_request("公钥无效"))?,
                BoxedUint::from_be_slice(&e, (e.len() * 8) as u32)
                    .map_err(|_| ApiError::bad_request("公钥无效"))?,
            )
            .map_err(|_| ApiError::bad_request("公钥无效"))?;
            Ok((alg, ParsedCoseKey::Rs256(RsaKey::<Sha256>::new(key))))
        }
        _ => Err(ApiError::bad_request("暂不支持的签名算法")),
    }
}

/// 仅校验公钥结构与算法，用于注册阶段提前拒绝畸形公钥。
fn validate_cose_key(cose_bytes: &[u8]) -> ApiResult<i64> {
    parse_cose_public_key(cose_bytes).map(|(alg, _)| alg)
}

fn verify_signature(
    cose_bytes: &[u8],
    signed: &[u8],
    signature: &[u8],
    expected_alg: i64,
) -> ApiResult<()> {
    let (alg, key) = parse_cose_public_key(cose_bytes)?;
    // 数据库单独存了 alg 列：与公钥自描述的算法不一致说明数据错位，必须失败而不是猜。
    if alg != expected_alg {
        return Err(ApiError::internal(format!(
            "公钥算法不一致：记录为 {expected_alg}，公钥声明 {alg}"
        )));
    }
    match key {
        ParsedCoseKey::Es256(key) => {
            // 规范要求 DER 编码，但部分实现使用 64 字节原始格式，两种都接受。
            let sig = P256Signature::from_der(signature)
                .or_else(|_| P256Signature::from_slice(signature))
                .map_err(|_| ApiError::bad_request("签名格式不正确"))?;
            key.verify(signed, &sig)
                .map_err(|_| ApiError::unauthorized("签名校验失败"))
        }
        ParsedCoseKey::Ed25519(key) => {
            let sig = Ed25519Signature::try_from(signature)
                .map_err(|_| ApiError::bad_request("签名格式不正确"))?;
            // verify_strict 同时拒绝弱公钥与非规范签名，避免 Ed25519 延展性边界问题。
            key.verify_strict(signed, &sig)
                .map_err(|_| ApiError::unauthorized("签名校验失败"))
        }
        ParsedCoseKey::Rs256(key) => {
            let sig = RsaSignature::try_from(signature)
                .map_err(|_| ApiError::bad_request("签名格式不正确"))?;
            key.verify(signed, &sig)
                .map_err(|_| ApiError::unauthorized("签名校验失败"))
        }
    }
}

// ------------------------------------------------------------------ 注册

pub struct RegisteredCredential {
    pub credential_id: String,
    /// COSE_Key 原始 CBOR 字节
    pub public_key: Vec<u8>,
    /// COSE 算法标识
    pub alg: i64,
    pub sign_count: u32,
    /// 认证器型号；全零 AAGUID 表示未提供，落库为 NULL。
    pub aaguid: Option<uuid::Uuid>,
    /// 是否允许备份（同步到云端）
    pub backup_eligible: bool,
    /// 当前是否已备份
    pub backup_state: bool,
}

/// 校验注册响应，返回可持久化的凭证。
pub fn verify_registration(
    credential: &serde_json::Value,
    expected_challenge: &str,
    allowed_origins: &[String],
    rp_id: &str,
) -> ApiResult<RegisteredCredential> {
    let response = credential
        .get("response")
        .ok_or_else(|| ApiError::bad_request("凭证缺少 response"))?;
    let response_id = credential_id_bytes(credential)?;

    let client_data_b64 = response
        .get("clientDataJSON")
        .and_then(|v| v.as_str())
        .ok_or_else(|| ApiError::bad_request("缺少 clientDataJSON"))?;
    verify_client_data(
        client_data_b64,
        "webauthn.create",
        expected_challenge,
        allowed_origins,
    )?;

    let attestation_b64 = response
        .get("attestationObject")
        .and_then(|v| v.as_str())
        .ok_or_else(|| ApiError::bad_request("缺少 attestationObject"))?;
    let attestation_bytes = b64url_decode(attestation_b64)?;

    let attestation: Cbor = ciborium::de::from_reader(attestation_bytes.as_slice())
        .map_err(|e| ApiError::bad_request(format!("attestationObject 解析失败：{e}")))?;
    let map = match &attestation {
        Cbor::Map(m) => m,
        _ => return Err(ApiError::bad_request("attestationObject 格式不正确")),
    };

    // 本站注册选项固定 attestation = none：只接受无证明声明，不做信任链校验。
    // 与其静默忽略未知 attStmt，不如明确拒绝其它格式，避免误以为验证过设备证明。
    let fmt = map
        .iter()
        .find_map(|(k, v)| match (k, v) {
            (Cbor::Text(t), Cbor::Text(f)) if t == "fmt" => Some(f.as_str()),
            _ => None,
        })
        .ok_or_else(|| ApiError::bad_request("attestationObject 缺少 fmt"))?;
    if fmt != "none" {
        return Err(ApiError::bad_request(format!(
            "不支持的 attestation 格式：{fmt}（仅接受 none）"
        )));
    }
    match map.iter().find_map(|(k, v)| match (k, v) {
        (Cbor::Text(t), v) if t == "attStmt" => Some(v),
        _ => None,
    }) {
        Some(Cbor::Map(stmt)) if stmt.is_empty() => {}
        _ => {
            return Err(ApiError::bad_request(
                "attestation = none 时 attStmt 必须为空",
            ))
        }
    }

    let auth_data_bytes = map
        .iter()
        .find_map(|(k, v)| match (k, v) {
            (Cbor::Text(t), Cbor::Bytes(b)) if t == "authData" => Some(b.clone()),
            _ => None,
        })
        .ok_or_else(|| ApiError::bad_request("attestationObject 缺少 authData"))?;

    let auth_data = parse_auth_data(&auth_data_bytes)?;
    check_rp_id(auth_data.rp_id_hash, rp_id)?;

    if auth_data.flags & FLAG_AT == 0 {
        return Err(ApiError::bad_request("缺少认证器凭证数据"));
    }

    let credential_id = auth_data
        .credential_id
        .clone()
        .ok_or_else(|| ApiError::bad_request("缺少凭证 ID"))?;
    if credential_id.is_empty() {
        return Err(ApiError::bad_request("凭证 ID 不能为空"));
    }
    if response_id != credential_id {
        return Err(ApiError::bad_request("凭证 ID 与认证器数据不一致"));
    }
    let cose_bytes = auth_data
        .cose_key
        .clone()
        .ok_or_else(|| ApiError::bad_request("缺少公钥"))?;
    // 注册阶段就校验完整公钥结构，避免畸形公钥入库后导致凭证永久不可用。
    let alg = validate_cose_key(&cose_bytes)?;

    Ok(RegisteredCredential {
        credential_id: b64url(&credential_id),
        public_key: cose_bytes,
        alg,
        sign_count: auth_data.sign_count,
        aaguid: auth_data.aaguid.and_then(aaguid_uuid),
        backup_eligible: auth_data.backup_eligible(),
        backup_state: auth_data.backup_state(),
    })
}

/// 16 字节 AAGUID → UUID。全零表示认证器未提供型号（attestation = none 时常见），返回 None。
fn aaguid_uuid(bytes: [u8; 16]) -> Option<uuid::Uuid> {
    if bytes.iter().all(|b| *b == 0) {
        return None;
    }
    Some(uuid::Uuid::from_bytes(bytes))
}

// ------------------------------------------------------------------ 认证

/// 一次成功断言的产物。
pub struct AssertionOutcome {
    /// 认证器返回的新计数器（同步型凭证恒为 0）
    pub sign_count: u32,
    /// 本次断言时凭证是否处于「已备份」状态；用于持续反映同步状态变化。
    pub backup_state: bool,
    /// 计数器检查结果。验证函数只负责检测，是否阻断由调用方按策略决定，
    /// 这样被拒绝的登录也能先写入审计。
    pub counter: CounterCheck,
}

/// 计数器策略：由注册时记录的可备份属性决定。
///
/// WebAuthn 把「计数器不递增」定义为**克隆信号而非证据**。同步型通行密钥
/// （iCloud 钥匙串、Google 密码管理器等）的计数器通常恒为 0，不能据此拒绝
/// 登录；设备绑定凭证的计数器才有参考价值，可以按更严格的策略处理。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CounterPolicy {
    /// 可同步凭证（backup_eligible = true）：异常只记录，不阻断。
    Synced,
    /// 设备绑定凭证（backup_eligible = false）：异常按克隆风险拒绝。
    DeviceBound,
    /// 历史数据（backup_eligible 未知）：沿用改造前的宽松规则。
    Unknown,
}

impl CounterPolicy {
    pub fn from_backup_eligible(backup_eligible: Option<bool>) -> Self {
        match backup_eligible {
            Some(true) => Self::Synced,
            Some(false) => Self::DeviceBound,
            None => Self::Unknown,
        }
    }

    /// 稳定的审计标识，避免把 `Debug` 输出写进日志后随重构漂移。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Synced => "synced",
            Self::DeviceBound => "device_bound",
            Self::Unknown => "unknown",
        }
    }
}

/// 一次断言的计数器检查结果。
#[derive(Debug, Clone, Copy)]
pub struct CounterCheck {
    pub stored: u32,
    pub presented: u32,
    pub policy: CounterPolicy,
}

impl CounterCheck {
    /// 是否为需要关注的回退/停滞。
    ///
    /// 同步凭证的 0 是正常值；设备绑定凭证一旦有过正计数，回到 0 同样异常。
    pub fn is_regression(self) -> bool {
        match self.policy {
            // 同步凭证：只把「非零且不递增」当作可疑，0 视为未实现计数器。
            CounterPolicy::Synced => {
                self.stored > 0 && self.presented > 0 && self.presented <= self.stored
            }
            // 设备绑定：出现过计数后，新值必须严格更大（含新值 0 的情况）。
            CounterPolicy::DeviceBound => self.stored > 0 && self.presented <= self.stored,
            // 历史数据：保持改造前的行为，双方非零才比较，避免把恒 0 误判为克隆。
            CounterPolicy::Unknown => {
                self.stored > 0 && self.presented > 0 && self.presented <= self.stored
            }
        }
    }

    /// 是否应阻断本次登录。同步凭证只记录风险信号，不阻断。
    pub fn blocks_login(self) -> bool {
        self.is_regression() && self.policy != CounterPolicy::Synced
    }
}

/// 凭证所属用户的 WebAuthn user handle：由用户 ID 派生的稳定、不可逆的 16 字节标识。
///
/// 注册时传给认证器，发现式登录时与断言响应中的 `userHandle` 比对。
pub fn user_handle(user_id: &str) -> String {
    let digest = Sha256::digest(user_id.as_bytes());
    b64url(&digest[..16])
}

/// 断言校验所需的上下文。
pub struct AssertionVerification<'a> {
    pub expected_challenge: &'a str,
    pub allowed_origins: &'a [String],
    pub rp_id: &'a str,
    pub stored: &'a PublicKey,
    pub stored_count: u32,
    pub backup_eligible: Option<bool>,
    /// 凭证所属用户 ID，用于计算期望的 `userHandle`。
    pub user_id: &'a str,
}

/// 校验断言响应中的 `userHandle` 与凭证所属用户一致。
///
/// 发现式登录没有在服务端预先绑定用户，规范要求认证器返回注册时保存的
/// user handle；缺失、格式错误或不匹配都必须拒绝。
fn verify_user_handle(response: &serde_json::Value, expected: &str) -> ApiResult<()> {
    let raw = response
        .get("userHandle")
        .and_then(|value| value.as_str())
        .ok_or_else(|| ApiError::bad_request("缺少 userHandle"))?;
    let presented = b64url_decode(raw)?;
    let expected =
        b64url_decode(expected).map_err(|_| ApiError::internal("userHandle 计算失败"))?;
    if presented != expected {
        return Err(ApiError::unauthorized("userHandle 与凭证所属账户不一致"));
    }
    Ok(())
}

/// 校验断言响应，返回新的签名计数器与备份状态。
///
/// 计数器回退不会在这里直接返回错误：调用方应检查 `outcome.counter`，
/// 先记录审计，再决定是否拒绝。
pub fn verify_assertion(
    credential: &serde_json::Value,
    ctx: &AssertionVerification<'_>,
) -> ApiResult<AssertionOutcome> {
    let response = credential
        .get("response")
        .ok_or_else(|| ApiError::bad_request("凭证缺少 response"))?;
    // 顶层 type / id / rawId 必须自洽；账户查找由 API 层按 id 完成。
    let _ = credential_id_bytes(credential)?;

    let client_data_b64 = response
        .get("clientDataJSON")
        .and_then(|v| v.as_str())
        .ok_or_else(|| ApiError::bad_request("缺少 clientDataJSON"))?;
    verify_client_data(
        client_data_b64,
        "webauthn.get",
        ctx.expected_challenge,
        ctx.allowed_origins,
    )?;
    verify_user_handle(response, &user_handle(ctx.user_id))?;

    let auth_data_b64 = response
        .get("authenticatorData")
        .and_then(|v| v.as_str())
        .ok_or_else(|| ApiError::bad_request("缺少 authenticatorData"))?;
    let signature_b64 = response
        .get("signature")
        .and_then(|v| v.as_str())
        .ok_or_else(|| ApiError::bad_request("缺少 signature"))?;

    let auth_data_bytes = b64url_decode(auth_data_b64)?;
    let signature = b64url_decode(signature_b64)?;
    let client_data_bytes = b64url_decode(client_data_b64)?;

    let auth_data = parse_auth_data(&auth_data_bytes)?;
    check_rp_id(auth_data.rp_id_hash, ctx.rp_id)?;

    // 签名覆盖：authenticatorData || SHA256(clientDataJSON)
    let client_data_hash = Sha256::digest(&client_data_bytes);
    let mut signed = auth_data.raw.to_vec();
    signed.extend_from_slice(&client_data_hash);

    // 公钥已经是原始字节，直接验签，不再经过 base64 解码。
    verify_signature(&ctx.stored.cose, &signed, &signature, ctx.stored.alg)?;

    Ok(AssertionOutcome {
        sign_count: auth_data.sign_count,
        backup_state: auth_data.backup_state(),
        counter: CounterCheck {
            stored: ctx.stored_count,
            presented: auth_data.sign_count,
            policy: CounterPolicy::from_backup_eligible(ctx.backup_eligible),
        },
    })
}

// ------------------------------------------------------------------ 选项构造

pub fn registration_options(
    rp_name: &str,
    rp_id: &str,
    challenge: &str,
    user_handle: &str,
    user_name: &str,
    display_name: &str,
    exclude: Vec<serde_json::Value>,
) -> serde_json::Value {
    serde_json::json!({
        "challenge": challenge,
        "rp": { "id": rp_id, "name": rp_name },
        "user": {
            "id": user_handle,
            "name": user_name,
            "displayName": display_name,
        },
        "pubKeyCredParams": [
            { "type": "public-key", "alg": ALG_ES256 },
            { "type": "public-key", "alg": ALG_RS256 },
            { "type": "public-key", "alg": ALG_EDDSA }
        ],
        "timeout": 120_000,
        "attestation": "none",
        "authenticatorSelection": {
            "residentKey": "required",
            "userVerification": "required"
        },
        "excludeCredentials": exclude,
    })
}

pub fn authentication_options(
    rp_id: &str,
    challenge: &str,
    allow: Vec<serde_json::Value>,
) -> serde_json::Value {
    serde_json::json!({
        "challenge": challenge,
        "rpId": rp_id,
        "timeout": 120_000,
        "userVerification": "required",
        "allowCredentials": allow,
    })
}

// ------------------------------------------------------------------ 测试

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer as EdSigner, SigningKey as EdSigningKey};
    use p256::ecdsa::SigningKey;

    const RP_ID: &str = "localhost";
    const ORIGIN: &str = "http://localhost:8080";
    const CRED_ID: &[u8] = b"test-credential-id-0001";
    const USER_ID: &str = "11111111-2222-3333-4444-555555555555";

    fn cose_key_bytes(key: &SigningKey) -> Vec<u8> {
        let point = key.verifying_key().to_sec1_point(false);
        let x = point.x().unwrap().to_vec();
        let y = point.y().unwrap().to_vec();
        let cose = Cbor::Map(vec![
            (Cbor::Integer(1.into()), Cbor::Integer(2.into())),
            (Cbor::Integer(3.into()), Cbor::Integer((-7).into())),
            (Cbor::Integer((-1).into()), Cbor::Integer(1.into())),
            (Cbor::Integer((-2).into()), Cbor::Bytes(x)),
            (Cbor::Integer((-3).into()), Cbor::Bytes(y)),
        ]);
        let mut buf = Vec::new();
        ciborium::ser::into_writer(&cose, &mut buf).unwrap();
        buf
    }

    fn ed25519_cose_key_bytes(key: &EdSigningKey) -> Vec<u8> {
        let cose = Cbor::Map(vec![
            (Cbor::Integer(1.into()), Cbor::Integer(1.into())),
            (Cbor::Integer(3.into()), Cbor::Integer((-8).into())),
            (Cbor::Integer((-1).into()), Cbor::Integer(6.into())),
            (
                Cbor::Integer((-2).into()),
                Cbor::Bytes(key.verifying_key().to_bytes().to_vec()),
            ),
        ]);
        let mut buf = Vec::new();
        ciborium::ser::into_writer(&cose, &mut buf).unwrap();
        buf
    }

    fn client_data(kind: &str, challenge: &str) -> String {
        let json = serde_json::json!({
            "type": kind,
            "challenge": challenge,
            "origin": ORIGIN,
            "crossOrigin": false,
        });
        b64url(json.to_string().as_bytes())
    }

    fn registration_payload(
        challenge: &str,
        cose_key: &[u8],
        flags: u8,
        aaguid: [u8; 16],
        fmt: &str,
        att_stmt: Cbor,
    ) -> serde_json::Value {
        registration_payload_for_credential_id(
            challenge, cose_key, flags, aaguid, fmt, att_stmt, CRED_ID,
        )
    }

    fn registration_payload_for_credential_id(
        challenge: &str,
        cose_key: &[u8],
        flags: u8,
        aaguid: [u8; 16],
        fmt: &str,
        att_stmt: Cbor,
        credential_id: &[u8],
    ) -> serde_json::Value {
        let rp_hash = Sha256::digest(RP_ID.as_bytes());
        let mut auth_data = Vec::new();
        auth_data.extend_from_slice(&rp_hash);
        auth_data.push(flags);
        auth_data.extend_from_slice(&0u32.to_be_bytes());
        auth_data.extend_from_slice(&aaguid);
        auth_data.extend_from_slice(&(credential_id.len() as u16).to_be_bytes());
        auth_data.extend_from_slice(credential_id);
        auth_data.extend_from_slice(cose_key);

        let attestation = Cbor::Map(vec![
            (Cbor::Text("fmt".into()), Cbor::Text(fmt.into())),
            (Cbor::Text("attStmt".into()), att_stmt),
            (Cbor::Text("authData".into()), Cbor::Bytes(auth_data)),
        ]);
        let mut att_bytes = Vec::new();
        ciborium::ser::into_writer(&attestation, &mut att_bytes).unwrap();

        serde_json::json!({
            "id": b64url(credential_id),
            "rawId": b64url(credential_id),
            "type": "public-key",
            "response": {
                "clientDataJSON": client_data("webauthn.create", challenge),
                "attestationObject": b64url(&att_bytes),
            }
        })
    }

    fn registration_response(challenge: &str, key: &SigningKey) -> serde_json::Value {
        registration_response_with_flags(challenge, key, FLAG_UP | FLAG_UV | FLAG_AT)
    }

    fn registration_response_with_flags(
        challenge: &str,
        key: &SigningKey,
        flags: u8,
    ) -> serde_json::Value {
        registration_response_full(challenge, key, flags, [0u8; 16])
    }

    /// 可自定义 flags 与 AAGUID 的注册响应，用于验证元数据解析。
    fn registration_response_full(
        challenge: &str,
        key: &SigningKey,
        flags: u8,
        aaguid: [u8; 16],
    ) -> serde_json::Value {
        registration_payload(
            challenge,
            &cose_key_bytes(key),
            flags,
            aaguid,
            "none",
            Cbor::Map(vec![]),
        )
    }

    fn ed25519_registration_response(
        challenge: &str,
        key: &EdSigningKey,
        flags: u8,
    ) -> serde_json::Value {
        registration_payload(
            challenge,
            &ed25519_cose_key_bytes(key),
            flags,
            [0u8; 16],
            "none",
            Cbor::Map(vec![]),
        )
    }

    fn assertion_auth_data(counter: u32, flags: u8) -> Vec<u8> {
        let rp_hash = Sha256::digest(RP_ID.as_bytes());
        let mut auth_data = Vec::new();
        auth_data.extend_from_slice(&rp_hash);
        auth_data.push(flags);
        auth_data.extend_from_slice(&counter.to_be_bytes());
        auth_data
    }

    fn assertion_json(challenge: &str, auth_data: &[u8], signature: &[u8]) -> serde_json::Value {
        let cdj = client_data("webauthn.get", challenge);
        serde_json::json!({
            "id": b64url(CRED_ID),
            "rawId": b64url(CRED_ID),
            "type": "public-key",
            "response": {
                "clientDataJSON": cdj,
                "authenticatorData": b64url(auth_data),
                "signature": b64url(signature),
                "userHandle": user_handle(USER_ID),
            }
        })
    }

    fn assertion_response(challenge: &str, key: &SigningKey, counter: u32) -> serde_json::Value {
        assertion_response_with_flags(challenge, key, counter, FLAG_UP | FLAG_UV)
    }

    fn assertion_response_with_flags(
        challenge: &str,
        key: &SigningKey,
        counter: u32,
        flags: u8,
    ) -> serde_json::Value {
        let auth_data = assertion_auth_data(counter, flags);
        let cdj = client_data("webauthn.get", challenge);
        let mut signed = auth_data.clone();
        signed.extend_from_slice(&Sha256::digest(b64url_decode(&cdj).unwrap()));

        let sig: p256::ecdsa::Signature = key.sign(&signed);
        let der = sig.to_der();
        assertion_json(challenge, &auth_data, der.as_bytes())
    }

    fn ed25519_assertion_response(
        challenge: &str,
        key: &EdSigningKey,
        counter: u32,
        flags: u8,
    ) -> serde_json::Value {
        let auth_data = assertion_auth_data(counter, flags);
        let cdj = client_data("webauthn.get", challenge);
        let mut signed = auth_data.clone();
        signed.extend_from_slice(&Sha256::digest(b64url_decode(&cdj).unwrap()));
        let sig: Ed25519Signature = EdSigner::sign(key, &signed);
        assertion_json(challenge, &auth_data, sig.to_bytes().as_slice())
    }

    /// 把注册结果转成「已存储的公钥」，模拟从数据库 BYTEA 读出。
    fn public_key_of(cred: &RegisteredCredential) -> PublicKey {
        PublicKey {
            cose: cred.public_key.clone(),
            alg: cred.alg,
        }
    }

    /// 断言校验上下文默认要求 `userHandle` 匹配测试用户。
    fn assertion_ctx<'a>(
        challenge: &'a str,
        origins: &'a [String],
        stored: &'a PublicKey,
        stored_count: u32,
        backup_eligible: Option<bool>,
    ) -> AssertionVerification<'a> {
        AssertionVerification {
            expected_challenge: challenge,
            allowed_origins: origins,
            rp_id: RP_ID,
            stored,
            stored_count,
            backup_eligible,
            user_id: USER_ID,
        }
    }

    #[test]
    fn registration_and_assertion_roundtrip() {
        let key = SigningKey::from_bytes(&[7u8; 32].into()).unwrap();
        let origins = vec![ORIGIN.to_string()];
        let challenge = new_challenge();

        let cred = registration_response(&challenge, &key);
        let verified = verify_registration(&cred, &challenge, &origins, RP_ID).unwrap();
        assert_eq!(verified.credential_id, b64url(b"test-credential-id-0001"));
        assert_eq!(verified.alg, -7);
        assert_eq!(verified.sign_count, 0);
        assert!(!verified.public_key.is_empty(), "必须拿到原始 COSE 字节");
        // 测试夹具的 AAGUID 全零，应被视为「未提供」。
        assert!(verified.aaguid.is_none());

        let stored = public_key_of(&verified);
        let assertion = assertion_response(&challenge, &key, 1);
        let outcome = verify_assertion(
            &assertion,
            &assertion_ctx(
                &challenge,
                &origins,
                &stored,
                0,
                Some(verified.backup_eligible),
            ),
        )
        .unwrap();
        assert_eq!(outcome.sign_count, 1);
        assert!(!outcome.counter.is_regression(), "首次计数不应被判定为回退");
    }

    #[test]
    fn records_backup_flags_and_aaguid() {
        let key = SigningKey::from_bytes(&[13u8; 32].into()).unwrap();
        let origins = vec![ORIGIN.to_string()];
        let challenge = new_challenge();
        let aaguid = [
            0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef, 0x01, 0x23, 0x45, 0x67, 0x89, 0xab,
            0xcd, 0xef,
        ];

        // BE + BS：可备份且已备份（典型同步型通行密钥）。
        let synced = registration_response_full(
            &challenge,
            &key,
            FLAG_UP | FLAG_UV | FLAG_AT | FLAG_BE | FLAG_BS,
            aaguid,
        );
        let verified = verify_registration(&synced, &challenge, &origins, RP_ID).unwrap();
        assert!(verified.backup_eligible);
        assert!(verified.backup_state);
        let uuid = verified.aaguid.expect("非全零 AAGUID 应被保留");
        assert_eq!(uuid.as_u128(), u128::from_be_bytes(aaguid));

        // 只有 BE：允许备份但尚未备份（设备本地凭证）。
        let local_challenge = new_challenge();
        let local = registration_response_full(
            &local_challenge,
            &key,
            FLAG_UP | FLAG_UV | FLAG_AT | FLAG_BE,
            [0u8; 16],
        );
        let verified =
            verify_registration(&local, &local_challenge, &origins, RP_ID).expect("同源数据应通过");
        assert!(verified.backup_eligible);
        assert!(!verified.backup_state);
    }

    #[test]
    fn requires_user_verification() {
        let key = SigningKey::from_bytes(&[11u8; 32].into()).unwrap();
        let origins = vec![ORIGIN.to_string()];
        let challenge = new_challenge();

        // 注册：UP 存在但 UV 缺失时必须拒绝，避免「无 PIN / 生物识别」的认证器混入。
        let no_uv = registration_response_with_flags(&challenge, &key, FLAG_UP | FLAG_AT);
        assert!(
            verify_registration(&no_uv, &challenge, &origins, RP_ID).is_err(),
            "注册缺少 UV 必须被拒绝"
        );

        let cred = registration_response(&challenge, &key);
        let verified = verify_registration(&cred, &challenge, &origins, RP_ID).unwrap();
        let stored = public_key_of(&verified);

        // 认证：UV 标志参与签名，缺失时同样必须拒绝。
        let no_uv_assertion = assertion_response_with_flags(&challenge, &key, 1, FLAG_UP);
        assert!(
            verify_assertion(
                &no_uv_assertion,
                &assertion_ctx(&challenge, &origins, &stored, 0, Some(false)),
            )
            .is_err(),
            "认证缺少 UV 必须被拒绝"
        );

        let assertion = assertion_response(&challenge, &key, 1);
        let outcome = verify_assertion(
            &assertion,
            &assertion_ctx(&challenge, &origins, &stored, 0, Some(false)),
        )
        .unwrap();
        assert_eq!(outcome.sign_count, 1);
    }

    #[test]
    fn rejects_wrong_challenge_origin_and_tampering() {
        let key = SigningKey::from_bytes(&[9u8; 32].into()).unwrap();
        let origins = vec![ORIGIN.to_string()];
        let challenge = new_challenge();

        let cred = registration_response(&challenge, &key);
        assert!(
            verify_registration(&cred, "another-challenge", &origins, RP_ID).is_err(),
            "挑战不匹配必须被拒绝"
        );
        assert!(
            verify_registration(&cred, &challenge, &["http://evil.example".into()], RP_ID).is_err(),
            "来源不匹配必须被拒绝"
        );
        assert!(
            verify_registration(&cred, &challenge, &origins, "example.com").is_err(),
            "rpId 不匹配必须被拒绝"
        );

        let verified = verify_registration(&cred, &challenge, &origins, RP_ID).unwrap();
        let stored = public_key_of(&verified);
        let mut assertion = assertion_response(&challenge, &key, 1);
        // 篡改签名
        let bad = b64url(&[0u8; 64]);
        assertion["response"]["signature"] = serde_json::json!(bad);
        assert!(
            verify_assertion(
                &assertion,
                &assertion_ctx(&challenge, &origins, &stored, 0, Some(false)),
            )
            .is_err(),
            "签名被篡改必须被拒绝"
        );
    }

    /// 用已注册的凭证验证一次断言，返回计数器检查结果。
    fn counter_check(
        registered: &RegisteredCredential,
        key: &SigningKey,
        stored: u32,
        presented: u32,
        backup_eligible: Option<bool>,
    ) -> CounterCheck {
        let origins = vec![ORIGIN.to_string()];
        let challenge = new_challenge();
        let assertion = assertion_response(&challenge, key, presented);
        let stored_key = public_key_of(registered);
        let outcome = verify_assertion(
            &assertion,
            &assertion_ctx(&challenge, &origins, &stored_key, stored, backup_eligible),
        )
        .unwrap();
        assert_eq!(outcome.sign_count, presented);
        outcome.counter
    }

    #[test]
    fn counter_policy_is_layered_by_backup_eligibility() {
        let key = SigningKey::from_bytes(&[17u8; 32].into()).unwrap();
        let origins = vec![ORIGIN.to_string()];
        let challenge = new_challenge();

        // 设备绑定凭证：注册时没有 BE 标志。
        let device = registration_response(&challenge, &key);
        let device = verify_registration(&device, &challenge, &origins, RP_ID).unwrap();
        assert!(!device.backup_eligible);

        let check = counter_check(&device, &key, 5, 5, Some(false));
        assert!(check.is_regression(), "计数停滞是克隆信号");
        assert!(check.blocks_login(), "设备绑定凭证应拒绝计数停滞");

        let check = counter_check(&device, &key, 5, 0, Some(false));
        assert!(check.blocks_login(), "设备绑定凭证把计数清零必须拒绝");

        let check = counter_check(&device, &key, 0, 0, Some(false));
        assert!(!check.is_regression(), "始终为 0 的设备绑定凭证不算回退");

        // 同步凭证：BE + BS。
        let synced = registration_response_full(
            &challenge,
            &key,
            FLAG_UP | FLAG_UV | FLAG_AT | FLAG_BE | FLAG_BS,
            [0u8; 16],
        );
        let synced = verify_registration(&synced, &challenge, &origins, RP_ID).unwrap();
        assert!(synced.backup_eligible);

        let check = counter_check(&synced, &key, 5, 3, Some(true));
        assert!(check.is_regression(), "同步凭证的计数回退仍应被记录");
        assert!(!check.blocks_login(), "同步凭证不因计数器阻断登录");

        let check = counter_check(&synced, &key, 5, 0, Some(true));
        assert!(!check.is_regression(), "同步凭证恒 0 是正常现象");

        // 历史数据：backup_eligible 未知，沿用旧的宽松规则。
        let check = counter_check(&device, &key, 5, 0, None);
        assert!(!check.is_regression(), "历史数据保持旧的宽松行为");
        let check = counter_check(&device, &key, 5, 5, None);
        assert!(check.blocks_login());
        assert_eq!(
            CounterPolicy::from_backup_eligible(Some(false)).as_str(),
            "device_bound"
        );
        assert_eq!(
            CounterPolicy::from_backup_eligible(Some(true)).as_str(),
            "synced"
        );
        assert_eq!(
            CounterPolicy::from_backup_eligible(None).as_str(),
            "unknown"
        );
    }

    #[test]
    fn eddsa_registration_and_assertion_roundtrip() {
        let key = EdSigningKey::from_bytes(&[21u8; 32]);
        let origins = vec![ORIGIN.to_string()];
        let challenge = new_challenge();

        let registration =
            ed25519_registration_response(&challenge, &key, FLAG_UP | FLAG_UV | FLAG_AT);
        let verified = verify_registration(&registration, &challenge, &origins, RP_ID).unwrap();
        assert_eq!(verified.alg, ALG_EDDSA);
        assert_eq!(verified.credential_id, b64url(CRED_ID));
        assert!(verified.aaguid.is_none());

        let stored = public_key_of(&verified);
        let assertion = ed25519_assertion_response(&challenge, &key, 1, FLAG_UP | FLAG_UV);
        let outcome = verify_assertion(
            &assertion,
            &assertion_ctx(&challenge, &origins, &stored, 0, Some(false)),
        )
        .unwrap();
        assert_eq!(outcome.sign_count, 1);
        assert!(!outcome.counter.is_regression());

        // 篡改 Ed25519 签名必须被拒绝。
        let mut tampered = assertion.clone();
        let mut sig = b64url_decode(tampered["response"]["signature"].as_str().unwrap()).unwrap();
        sig[0] ^= 0x01;
        tampered["response"]["signature"] = serde_json::json!(b64url(&sig));
        assert!(
            verify_assertion(
                &tampered,
                &assertion_ctx(
                    &challenge,
                    &origins,
                    &stored,
                    0,
                    Some(verified.backup_eligible),
                ),
            )
            .is_err(),
            "篡改 Ed25519 签名必须被拒绝"
        );

        // 换一把密钥伪造的断言必须被拒绝。
        let other_key = EdSigningKey::from_bytes(&[22u8; 32]);
        let forged = ed25519_assertion_response(&challenge, &other_key, 1, FLAG_UP | FLAG_UV);
        assert!(
            verify_assertion(
                &forged,
                &assertion_ctx(&challenge, &origins, &stored, 0, Some(false)),
            )
            .is_err(),
            "非对应私钥签名的断言必须被拒绝"
        );

        // 存储的 alg 列与 COSE 公钥声明不一致时必须失败。
        let wrong_alg = PublicKey {
            cose: verified.public_key.clone(),
            alg: ALG_ES256,
        };
        assert!(
            verify_assertion(
                &assertion,
                &assertion_ctx(&challenge, &origins, &wrong_alg, 0, Some(false)),
            )
            .is_err(),
            "alg 记录与公钥不一致必须被拒绝"
        );

        // Ed25519 断言同样强制 UV。
        let no_uv = ed25519_assertion_response(&challenge, &key, 1, FLAG_UP);
        assert!(
            verify_assertion(
                &no_uv,
                &assertion_ctx(&challenge, &origins, &stored, 0, Some(false)),
            )
            .is_err(),
            "Ed25519 断言缺少 UV 必须被拒绝"
        );
    }

    #[test]
    fn registration_options_advertise_supported_algorithms() {
        let options = registration_options(
            "LightStar",
            RP_ID,
            "challenge",
            "handle",
            "user@example.com",
            "User",
            vec![],
        );
        assert_eq!(options["attestation"], "none");
        let algs = options["pubKeyCredParams"]
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| entry["alg"].as_i64().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(algs, vec![ALG_ES256, ALG_RS256, ALG_EDDSA]);
        assert_eq!(
            options["authenticatorSelection"]["userVerification"],
            "required"
        );
    }

    #[test]
    fn rejects_non_none_attestation_and_mismatched_credential_ids() {
        let key = SigningKey::from_bytes(&[23u8; 32].into()).unwrap();
        let origins = vec![ORIGIN.to_string()];
        let challenge = new_challenge();
        let flags = FLAG_UP | FLAG_UV | FLAG_AT;

        // 仅接受 attestation = none，其它格式不做「静默忽略」。
        let packed = registration_payload(
            &challenge,
            &cose_key_bytes(&key),
            flags,
            [0u8; 16],
            "packed",
            Cbor::Map(vec![]),
        );
        assert!(verify_registration(&packed, &challenge, &origins, RP_ID).is_err());

        // fmt = none 时 attStmt 必须为空。
        let non_empty_stmt = registration_payload(
            &challenge,
            &cose_key_bytes(&key),
            flags,
            [0u8; 16],
            "none",
            Cbor::Map(vec![(Cbor::Text("sig".into()), Cbor::Bytes(vec![0u8; 4]))]),
        );
        assert!(verify_registration(&non_empty_stmt, &challenge, &origins, RP_ID).is_err());

        // 顶层 id / rawId / type 与 authData 不一致必须拒绝。
        let mut wrong_id = registration_response(&challenge, &key);
        wrong_id["id"] = serde_json::json!(b64url(b"other-credential"));
        assert!(verify_registration(&wrong_id, &challenge, &origins, RP_ID).is_err());

        let mut wrong_raw_id = registration_response(&challenge, &key);
        wrong_raw_id["rawId"] = serde_json::json!(b64url(b"other-credential"));
        assert!(verify_registration(&wrong_raw_id, &challenge, &origins, RP_ID).is_err());

        let mut wrong_type = registration_response(&challenge, &key);
        wrong_type["type"] = serde_json::json!("password");
        assert!(verify_registration(&wrong_type, &challenge, &origins, RP_ID).is_err());

        // 合法请求仍然通过。
        let verified = verify_registration(
            &registration_response(&challenge, &key),
            &challenge,
            &origins,
            RP_ID,
        )
        .unwrap();
        let stored = public_key_of(&verified);

        // 断言顶层 rawId 与 id 不一致同样拒绝。
        let mut bad_assertion = assertion_response(&challenge, &key, 1);
        bad_assertion["rawId"] = serde_json::json!(b64url(b"other-credential"));
        assert!(verify_assertion(
            &bad_assertion,
            &assertion_ctx(&challenge, &origins, &stored, 0, Some(false)),
        )
        .is_err());
    }

    #[test]
    fn algorithm_allowlist_and_rsa_key_bounds() {
        assert_eq!(bit_len(&[]), 0);
        assert_eq!(bit_len(&[0, 0]), 0);
        assert_eq!(bit_len(&[0x01]), 1);
        assert_eq!(bit_len(&[0x80]), 8);
        assert_eq!(bit_len(&[0x01, 0x00]), 9);

        // 未支持算法：ES384（-35）必须被白名单拒绝。
        let es384 = Cbor::Map(vec![
            (Cbor::Integer(1.into()), Cbor::Integer(2.into())),
            (Cbor::Integer(3.into()), Cbor::Integer((-35).into())),
        ]);
        assert!(cose_algorithm(&es384).is_err());

        // 1024 位 RSA 公钥在验签前就应因位数不足被拒绝。
        let weak_rsa = Cbor::Map(vec![
            (Cbor::Integer(1.into()), Cbor::Integer(3.into())),
            (Cbor::Integer(3.into()), Cbor::Integer((ALG_RS256).into())),
            (Cbor::Integer((-1).into()), Cbor::Bytes(vec![0xFF; 128])),
            (Cbor::Integer((-2).into()), Cbor::Bytes(vec![1, 0, 1])),
        ]);
        let mut buf = Vec::new();
        ciborium::ser::into_writer(&weak_rsa, &mut buf).unwrap();
        assert!(
            verify_signature(&buf, b"signed-data", &[0u8; 128], ALG_RS256).is_err(),
            "小于 2048 位的 RSA 公钥必须被拒绝"
        );

        // RSA 指数必须为大于等于 3 的奇数。
        let even_exponent = Cbor::Map(vec![
            (Cbor::Integer(1.into()), Cbor::Integer(3.into())),
            (Cbor::Integer(3.into()), Cbor::Integer((ALG_RS256).into())),
            (Cbor::Integer((-1).into()), Cbor::Bytes(vec![0xFF; 256])),
            (Cbor::Integer((-2).into()), Cbor::Bytes(vec![1, 0, 0])),
        ]);
        let mut buf = Vec::new();
        ciborium::ser::into_writer(&even_exponent, &mut buf).unwrap();
        assert!(verify_signature(&buf, b"signed-data", &[0u8; 256], ALG_RS256).is_err());
    }

    #[test]
    fn rejects_cross_origin_client_data_and_invalid_top_origin() {
        let origins = vec![ORIGIN.to_string()];
        let challenge = "origin-test-challenge";

        let valid = client_data("webauthn.get", challenge);
        assert!(verify_client_data(&valid, "webauthn.get", challenge, &origins).is_ok());

        // 本站没有跨源 iframe 业务：crossOrigin=true 一律拒绝。
        let cross_origin = serde_json::json!({
            "type": "webauthn.get",
            "challenge": challenge,
            "origin": ORIGIN,
            "crossOrigin": true,
            "topOrigin": ORIGIN,
        });
        let encoded = b64url(cross_origin.to_string().as_bytes());
        assert!(
            verify_client_data(&encoded, "webauthn.get", challenge, &origins).is_err(),
            "crossOrigin=true 必须被拒绝"
        );

        // 若响应携带 topOrigin，也必须命中允许来源。
        let bad_top_origin = serde_json::json!({
            "type": "webauthn.get",
            "challenge": challenge,
            "origin": ORIGIN,
            "crossOrigin": false,
            "topOrigin": "https://evil.example",
        });
        let encoded = b64url(bad_top_origin.to_string().as_bytes());
        assert!(
            verify_client_data(&encoded, "webauthn.get", challenge, &origins).is_err(),
            "不在允许来源内的 topOrigin 必须被拒绝"
        );
    }

    #[test]
    fn registration_rejects_malformed_public_key_and_empty_credential_id() {
        let origins = vec![ORIGIN.to_string()];
        let challenge = new_challenge();
        let flags = FLAG_UP | FLAG_UV | FLAG_AT;

        // 算法在白名单内但 P-256 曲线点无效（全零点），注册阶段就必须拒绝。
        let bad_p256 = Cbor::Map(vec![
            (Cbor::Integer(1.into()), Cbor::Integer(2.into())),
            (Cbor::Integer(3.into()), Cbor::Integer(ALG_ES256.into())),
            (Cbor::Integer((-1).into()), Cbor::Integer(1.into())),
            (Cbor::Integer((-2).into()), Cbor::Bytes(vec![0u8; 32])),
            (Cbor::Integer((-3).into()), Cbor::Bytes(vec![0u8; 32])),
        ]);
        let mut bad_p256_bytes = Vec::new();
        ciborium::ser::into_writer(&bad_p256, &mut bad_p256_bytes).unwrap();
        let malformed = registration_payload(
            &challenge,
            &bad_p256_bytes,
            flags,
            [0u8; 16],
            "none",
            Cbor::Map(vec![]),
        );
        assert!(
            verify_registration(&malformed, &challenge, &origins, RP_ID).is_err(),
            "无效 P-256 公钥必须在注册阶段被拒绝"
        );

        // 1024 位 RSA 公钥同样必须在注册阶段因位数不足被拒绝。
        let weak_rsa = Cbor::Map(vec![
            (Cbor::Integer(1.into()), Cbor::Integer(3.into())),
            (Cbor::Integer(3.into()), Cbor::Integer(ALG_RS256.into())),
            (Cbor::Integer((-1).into()), Cbor::Bytes(vec![0xFF; 128])),
            (Cbor::Integer((-2).into()), Cbor::Bytes(vec![1, 0, 1])),
        ]);
        let mut weak_rsa_bytes = Vec::new();
        ciborium::ser::into_writer(&weak_rsa, &mut weak_rsa_bytes).unwrap();
        let malformed = registration_payload(
            &challenge,
            &weak_rsa_bytes,
            flags,
            [0u8; 16],
            "none",
            Cbor::Map(vec![]),
        );
        assert!(
            verify_registration(&malformed, &challenge, &origins, RP_ID).is_err(),
            "弱 RSA 公钥必须在注册阶段被拒绝"
        );

        // 顶层 id 为空直接拒绝。
        let empty_id = registration_payload_for_credential_id(
            &challenge,
            &bad_p256_bytes,
            flags,
            [0u8; 16],
            "none",
            Cbor::Map(vec![]),
            b"",
        );
        assert!(verify_registration(&empty_id, &challenge, &origins, RP_ID).is_err());

        // 顶层 id 非空、但 authData 内凭证 ID 为空，也必须拒绝。
        let key = SigningKey::from_bytes(&[31u8; 32].into()).unwrap();
        let cose = cose_key_bytes(&key);
        let mut empty_auth_data_id = registration_payload_for_credential_id(
            &challenge,
            &cose,
            flags,
            [0u8; 16],
            "none",
            Cbor::Map(vec![]),
            b"",
        );
        empty_auth_data_id["id"] = serde_json::json!(b64url(b"non-empty-id"));
        empty_auth_data_id["rawId"] = serde_json::json!(b64url(b"non-empty-id"));
        assert!(
            verify_registration(&empty_auth_data_id, &challenge, &origins, RP_ID).is_err(),
            "authData 内空凭证 ID 必须被拒绝"
        );
    }

    #[test]
    fn assertion_requires_matching_user_handle() {
        let key = SigningKey::from_bytes(&[33u8; 32].into()).unwrap();
        let origins = vec![ORIGIN.to_string()];
        let challenge = new_challenge();
        let registration = registration_response(&challenge, &key);
        let verified = verify_registration(&registration, &challenge, &origins, RP_ID).unwrap();
        let stored = public_key_of(&verified);
        let assertion = assertion_response(&challenge, &key, 1);
        let ctx = assertion_ctx(&challenge, &origins, &stored, 0, Some(false));

        assert!(verify_assertion(&assertion, &ctx).is_ok());

        // 发现式登录缺失 userHandle 必须拒绝。
        let mut missing = assertion.clone();
        missing["response"]
            .as_object_mut()
            .unwrap()
            .remove("userHandle");
        assert!(verify_assertion(&missing, &ctx).is_err());

        // userHandle 为 null 同样视为缺失。
        let mut null_handle = assertion.clone();
        null_handle["response"]["userHandle"] = serde_json::Value::Null;
        assert!(verify_assertion(&null_handle, &ctx).is_err());

        // 指向其它账户的 userHandle 必须拒绝。
        let mut wrong_handle = assertion.clone();
        wrong_handle["response"]["userHandle"] = serde_json::json!(user_handle("other-user"));
        assert!(verify_assertion(&wrong_handle, &ctx).is_err());

        // 非法 base64url 格式必须拒绝。
        let mut invalid_handle = assertion.clone();
        invalid_handle["response"]["userHandle"] = serde_json::json!("%%%");
        assert!(verify_assertion(&invalid_handle, &ctx).is_err());
    }
}
