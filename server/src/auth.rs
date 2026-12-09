use argon2::password_hash::rand_core::OsRng;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use axum::http::HeaderMap;
use axum::http::StatusCode;
use jsonwebtoken::errors::ErrorKind;
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};

use crate::error::{ApiError, ApiResult};
use crate::state::AppState;

pub const ACCESS_TTL_SECS: i64 = 15 * 60;
pub const REFRESH_TTL_SECS: i64 = 7 * 24 * 60 * 60;
pub const REFRESH_COOKIE: &str = "lightstar_refresh";
const COOKIE_PATH: &str = "/";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Claims {
    pub sub: String,
    pub email: String,
    pub name: String,
    pub exp: i64,
    pub iat: i64,
    /// access / refresh；旧 token 无此字段时按 access 处理。
    #[serde(default = "default_access_type")]
    pub typ: String,
}

fn default_access_type() -> String {
    "access".to_string()
}

/// 当前登录用户（从 `Authorization: Bearer` 或 HttpOnly Cookie 解析）。
#[derive(Debug, Clone)]
pub struct AuthUser {
    pub id: String,
    pub email: String,
    pub name: String,
}

pub fn hash_password(password: &str) -> ApiResult<String> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| ApiError::internal(format!("密码哈希失败：{e}")))
}

pub fn verify_password(hash: &str, password: &str) -> bool {
    match PasswordHash::new(hash) {
        Ok(parsed) => Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok(),
        Err(_) => false,
    }
}

pub fn issue_access_token(secret: &str, id: &str, email: &str, name: &str) -> ApiResult<String> {
    issue_token(secret, id, email, name, ACCESS_TTL_SECS, "access")
}

pub fn issue_refresh_token(secret: &str, id: &str, email: &str, name: &str) -> ApiResult<String> {
    issue_token(secret, id, email, name, REFRESH_TTL_SECS, "refresh")
}

fn issue_token(
    secret: &str,
    id: &str,
    email: &str,
    name: &str,
    ttl: i64,
    typ: &str,
) -> ApiResult<String> {
    let now = chrono_now();
    let claims = Claims {
        sub: id.to_string(),
        email: email.to_string(),
        name: name.to_string(),
        iat: now,
        exp: now + ttl,
        typ: typ.to_string(),
    };
    encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(secret.as_bytes()),
    )
    .map_err(|e| ApiError::internal(format!("签发令牌失败：{e}")))
}

/// 解析任意令牌。过期与非过期错误分开，便于前端区分「续期」与「无效」。
pub fn decode_token(secret: &str, token: &str) -> Result<Claims, ErrorKind> {
    decode::<Claims>(
        token,
        &DecodingKey::from_secret(secret.as_bytes()),
        &Validation::default(),
    )
    .map(|d| d.claims)
    .map_err(|e| e.kind().clone())
}

/// 只接受 refresh 类型的令牌。
pub fn decode_refresh_token(secret: &str, token: &str) -> Option<Claims> {
    let claims = decode_token(secret, token).ok()?;
    if claims.typ == "refresh" {
        Some(claims)
    } else {
        None
    }
}

fn chrono_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// 读取 Cookie 中指定名称的值。
fn cookie_value(headers: &HeaderMap, name: &str) -> Option<String> {
    let raw = headers.get(axum::http::header::COOKIE)?.to_str().ok()?;
    raw.split(';')
        .filter_map(|part| part.trim().split_once('='))
        .find(|(k, _)| *k == name)
        .map(|(_, v)| v.trim().to_string())
}

/// 从请求中读取 HttpOnly 的 refresh token。
pub fn refresh_token_from_headers(headers: &HeaderMap) -> Option<String> {
    cookie_value(headers, REFRESH_COOKIE)
}

fn token_from_header(headers: &HeaderMap) -> Option<String> {
    let raw = headers
        .get(axum::http::header::AUTHORIZATION)?
        .to_str()
        .ok()?;
    raw.strip_prefix("Bearer ")
        .or_else(|| raw.strip_prefix("bearer "))
        .map(|s| s.trim().to_string())
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let token = token_from_header(&parts.headers)
            .ok_or_else(|| ApiError::unauthorized("请先登录"))?;

        let claims = decode_token(&state.jwt_secret, &token).map_err(|kind| {
            if kind == ErrorKind::ExpiredSignature {
                ApiError::new(StatusCode::UNAUTHORIZED, "token_expired", "登录已过期")
            } else {
                ApiError::unauthorized("登录状态已失效，请重新登录")
            }
        })?;
        if claims.typ == "refresh" {
            return Err(ApiError::unauthorized("请使用访问令牌"));
        }

        Ok(AuthUser {
            id: claims.sub,
            email: claims.email,
            name: claims.name,
        })
    }
}

/// 把 refresh token 写入 HttpOnly Cookie（JS 读不到，防 XSS 窃取）。
pub fn session_headers(refresh_token: &str, secure: bool) -> HeaderMap {
    let mut headers = HeaderMap::new();
    let secure_attr = if secure { "; Secure" } else { "" };
    let cookie = format!(
        "{REFRESH_COOKIE}={refresh_token}; Path={COOKIE_PATH}; HttpOnly; SameSite=Strict; Max-Age={REFRESH_TTL_SECS}{secure_attr}"
    );
    if let Ok(value) = cookie.parse() {
        headers.insert(axum::http::header::SET_COOKIE, value);
    }
    headers
}

/// 清除 refresh Cookie（退出登录）。
pub fn clear_session_headers() -> HeaderMap {
    let mut headers = HeaderMap::new();
    let cookie = format!(
        "{REFRESH_COOKIE}=; Path={COOKIE_PATH}; HttpOnly; SameSite=Strict; Max-Age=0"
    );
    if let Ok(value) = cookie.parse() {
        headers.insert(axum::http::header::SET_COOKIE, value);
    }
    headers
}

pub fn now_iso() -> String {
    // PostgREST 接受 ISO8601，这里只需要一个可比较的时间戳。
    let secs = chrono_now();
    let days = secs / 86_400;
    let rem = secs % 86_400;
    let (y, m, d) = civil_from_days(days as i64);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

/// Howard Hinnant 的 days -> civil date 算法。
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as i64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}
