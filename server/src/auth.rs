//! 认证：密码哈希、会话 Cookie、当前用户提取。
//!
//! 采用 BFF 形态——浏览器不持有任何 token，只持有一个 HttpOnly 的会话 ID；
//! 身份与权限全部由服务端在请求时解析，因此可以即时吊销。

use argon2::password_hash::rand_core::OsRng;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use axum::http::HeaderMap;

use crate::error::{ApiError, ApiResult};
use crate::session::SESSION_MAX_SECS;
use crate::state::AppState;

/// 会话 Cookie 的名称。
pub const SESSION_COOKIE: &str = "lightstar_session";

/// 当前登录用户。只带用户 ID 与当前会话句柄，其余信息由 handler 按需查库。
#[derive(Debug, Clone)]
pub struct AuthUser {
    pub id: String,
    /// 当前会话的公开句柄（不是 Cookie 中的会话 ID），用于在设备列表中标记「当前设备」。
    pub session_id: String,
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let sid = cookie_value(&parts.headers, SESSION_COOKIE)
            .ok_or_else(|| ApiError::unauthorized("请先登录"))?;

        // 会话不存在或已过期 → 401；存储不可用 → 503；命中则滑动续期。
        let session = state
            .sessions
            .touch(&sid)
            .await?
            .ok_or_else(|| ApiError::unauthorized("登录已过期，请重新登录"))?;

        Ok(AuthUser {
            id: session.user_id,
            session_id: session.handle,
        })
    }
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

/// 读取 Cookie 中指定名称的值。
pub fn cookie_value(headers: &HeaderMap, name: &str) -> Option<String> {
    let raw = headers.get(axum::http::header::COOKIE)?.to_str().ok()?;
    raw.split(';')
        .filter_map(|part| part.trim().split_once('='))
        .find(|(k, _)| *k == name)
        .map(|(_, v)| v.trim().to_string())
}

fn set_cookie(value: String) -> HeaderMap {
    let mut headers = HeaderMap::new();
    if let Ok(parsed) = value.parse() {
        headers.insert(axum::http::header::SET_COOKIE, parsed);
    }
    headers
}

/// 下发会话 Cookie。
///
/// - `HttpOnly`：XSS 读不到，这是 BFF 的核心收益。
/// - `SameSite=Lax`：挡住跨站 POST，同时保留从外部链接进入时的登录态。
/// - `Path=/`：全站可用；因为前后端同源，不存在跨域下发问题。
/// - `Max-Age`：取 30 天绝对上限，而不是 7 天空闲上限。空闲 7 天由服务端
///   `SessionStore::touch` 判定；浏览器保留 Cookie 不会延长会话有效期。
pub fn session_cookie(sid: &str, secure: bool) -> HeaderMap {
    let secure_attr = if secure { "; Secure" } else { "" };
    set_cookie(format!(
        "{SESSION_COOKIE}={sid}; Path=/; HttpOnly; SameSite=Lax; Max-Age={SESSION_MAX_SECS}{secure_attr}"
    ))
}

/// 清除会话 Cookie（登出）。
pub fn clear_session_headers() -> HeaderMap {
    set_cookie(format!(
        "{SESSION_COOKIE}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0"
    ))
}

pub fn now_iso() -> String {
    // PostgREST 接受 ISO8601，这里只需要一个可比较的时间戳。
    let secs = chrono_now();
    let days = secs / 86_400;
    let rem = secs % 86_400;
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

fn chrono_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Howard Hinnant 的 days -> civil date 算法。
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cookie_roundtrip() {
        let mut headers = HeaderMap::new();
        headers.insert(
            axum::http::header::COOKIE,
            "a=1; lightstar_session=abc123; b=2".parse().unwrap(),
        );
        assert_eq!(
            cookie_value(&headers, SESSION_COOKIE),
            Some("abc123".to_string())
        );
        assert_eq!(cookie_value(&headers, "missing"), None);
    }

    #[test]
    fn session_cookie_flags() {
        let headers = session_cookie("sid", true);
        let raw = headers
            .get(axum::http::header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .to_string();
        assert!(raw.contains("HttpOnly"));
        assert!(raw.contains("SameSite=Lax"));
        assert!(raw.contains("Secure"));
        // Cookie 保留到 30 天绝对上限；7 天空闲由服务端会话判定。
        assert!(raw.contains("Max-Age=2592000"));
    }
}
