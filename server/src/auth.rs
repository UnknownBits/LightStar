use argon2::password_hash::rand_core::OsRng;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use axum::extract::{FromRequestParts, Request, State};
use axum::http::request::Parts;
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use jsonwebtoken::errors::ErrorKind;
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};

use crate::error::{ApiError, ApiResult};
use crate::state::AppState;

pub const ACCESS_TTL_SECS: i64 = 15 * 60;
pub const REFRESH_TTL_SECS: i64 = 7 * 24 * 60 * 60;
pub const ACCESS_COOKIE: &str = "lightstar_access";
pub const REFRESH_COOKIE: &str = "lightstar_refresh";
/// 自定义请求头：Cookie 鉴权下用于区分同源请求与跨站伪造请求。
const CSRF_HEADER: &str = "x-lightstar-csrf";
const COOKIE_PATH: &str = "/";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Claims {
    pub sub: String,
    pub email: String,
    pub exp: i64,
    pub iat: i64,
    /// access / refresh；旧 token 无此字段时按 access 处理。
    #[serde(default = "default_access_type")]
    pub typ: String,
}

fn default_access_type() -> String {
    "access".to_string()
}

/// 当前登录用户（由会话中间件从 HttpOnly 的 access Cookie 解析）。
#[derive(Debug, Clone)]
pub struct AuthUser {
    pub id: String,
    pub email: String,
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

pub fn issue_access_token(secret: &str, id: &str, email: &str) -> ApiResult<String> {
    issue_token(secret, id, email, ACCESS_TTL_SECS, "access")
}

pub fn issue_refresh_token(secret: &str, id: &str, email: &str) -> ApiResult<String> {
    issue_token(secret, id, email, REFRESH_TTL_SECS, "refresh")
}

fn issue_token(
    secret: &str,
    id: &str,
    email: &str,
    ttl: i64,
    typ: &str,
) -> ApiResult<String> {
    let now = chrono_now();
    let claims = Claims {
        sub: id.to_string(),
        email: email.to_string(),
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

fn access_token_from_headers(headers: &HeaderMap) -> Option<String> {
    cookie_value(headers, ACCESS_COOKIE)
}

fn authenticate_access(secret: &str, token: &str) -> Result<AuthUser, ErrorKind> {
    let claims = decode_token(secret, token)?;
    if claims.typ != "access" {
        return Err(ErrorKind::InvalidToken);
    }
    Ok(AuthUser {
        id: claims.sub,
        email: claims.email,
    })
}

/// 用 refresh Cookie 换一个新的 access Cookie。
fn refresh_session(state: &AppState, refresh_token: Option<&str>) -> Option<(AuthUser, String)> {
    let claims = decode_refresh_token(&state.jwt_secret, refresh_token?)?;
    let access = issue_access_token(&state.jwt_secret, &claims.sub, &claims.email).ok()?;
    Some((
        AuthUser {
            id: claims.sub,
            email: claims.email,
        },
        access,
    ))
}

/// 会话中间件的结果，供 `AuthUser` 提取器消费。
#[derive(Debug, Clone)]
enum AuthOutcome {
    Authenticated(AuthUser),
    Expired,
    Anonymous,
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        _state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        match parts.extensions.get::<AuthOutcome>() {
            Some(AuthOutcome::Authenticated(user)) => Ok(user.clone()),
            Some(AuthOutcome::Expired) => Err(ApiError::new(
                StatusCode::UNAUTHORIZED,
                "token_expired",
                "登录已过期",
            )),
            _ => Err(ApiError::unauthorized("请先登录")),
        }
    }
}

fn is_mutating(method: &Method) -> bool {
    method == Method::POST
        || method == Method::PUT
        || method == Method::PATCH
        || method == Method::DELETE
}

fn has_csrf_header(headers: &HeaderMap) -> bool {
    headers
        .get(CSRF_HEADER)
        .and_then(|value| value.to_str().ok())
        == Some("1")
}

/// 会自行签发/清除会话 Cookie 的端点：中间件不再做自动续期，避免覆盖处理结果。
fn endpoint_sets_session(path: &str) -> bool {
    [
        "/auth/login",
        "/auth/register",
        "/auth/logout",
        "/passkeys/login/finish",
    ]
    .iter()
    .any(|suffix| path.ends_with(suffix))
}

/// BFF 会话中间件：
/// - 从 HttpOnly access Cookie 识别用户；
/// - access 过期时用 HttpOnly refresh Cookie 静默续期，并把新 access Cookie 附回响应；
/// - 浏览器 JS 全程接触不到任何令牌。
pub async fn session_middleware(
    State(state): State<AppState>,
    mut req: Request,
    next: Next,
) -> Response {
    // Cookie 会被浏览器自动携带，因此写请求必须带自定义头（跨站请求无法携带）。
    if is_mutating(req.method()) && !has_csrf_header(req.headers()) {
        return ApiError::new(StatusCode::FORBIDDEN, "csrf_rejected", "请求来源校验失败")
            .into_response();
    }

    let skip_refresh = endpoint_sets_session(req.uri().path());
    let access_token = access_token_from_headers(req.headers());
    let refresh_token = refresh_token_from_headers(req.headers());

    let mut refreshed_access = None;
    let outcome = match access_token
        .as_deref()
        .map(|token| authenticate_access(&state.jwt_secret, token))
    {
        Some(Ok(user)) => AuthOutcome::Authenticated(user),
        Some(Err(kind)) => {
            let refreshed = if skip_refresh {
                None
            } else {
                refresh_session(&state, refresh_token.as_deref())
            };
            match refreshed {
                Some((user, token)) => {
                    refreshed_access = Some(token);
                    AuthOutcome::Authenticated(user)
                }
                None if kind == ErrorKind::ExpiredSignature => AuthOutcome::Expired,
                None => AuthOutcome::Anonymous,
            }
        }
        None => {
            let refreshed = if skip_refresh {
                None
            } else {
                refresh_session(&state, refresh_token.as_deref())
            };
            match refreshed {
                Some((user, token)) => {
                    refreshed_access = Some(token);
                    AuthOutcome::Authenticated(user)
                }
                None => AuthOutcome::Anonymous,
            }
        }
    };

    req.extensions_mut().insert(outcome);

    let mut response = next.run(req).await;
    if let Some(token) = refreshed_access {
        // 处理器自己设置了会话 Cookie 时（例如登录/改资料）以处理器为准。
        if !response.headers().contains_key(header::SET_COOKIE) {
            if let Some(value) =
                cookie_header(ACCESS_COOKIE, &token, ACCESS_TTL_SECS, state.cookie_secure)
            {
                response.headers_mut().append(header::SET_COOKIE, value);
            }
        }
    }
    response
}

/// 生成一个 HttpOnly 会话 Cookie 头。
fn cookie_header(name: &str, value: &str, max_age: i64, secure: bool) -> Option<HeaderValue> {
    let secure_attr = if secure { "; Secure" } else { "" };
    let cookie = format!(
        "{name}={value}; Path={COOKIE_PATH}; HttpOnly; SameSite=Strict; Max-Age={max_age}{secure_attr}"
    );
    HeaderValue::from_str(&cookie).ok()
}

/// 登录成功后同时下发 access 与 refresh Cookie。
pub fn session_headers(access_token: &str, refresh_token: &str, secure: bool) -> HeaderMap {
    let mut headers = HeaderMap::new();
    if let Some(value) = cookie_header(ACCESS_COOKIE, access_token, ACCESS_TTL_SECS, secure) {
        headers.append(header::SET_COOKIE, value);
    }
    if let Some(value) = cookie_header(REFRESH_COOKIE, refresh_token, REFRESH_TTL_SECS, secure) {
        headers.append(header::SET_COOKIE, value);
    }
    headers
}

/// 清除两个会话 Cookie（退出登录）。
pub fn clear_session_headers() -> HeaderMap {
    let mut headers = HeaderMap::new();
    for name in [ACCESS_COOKIE, REFRESH_COOKIE] {
        if let Some(value) = cookie_header(name, "", 0, false) {
            headers.append(header::SET_COOKIE, value);
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &str = "test-secret-at-least-32-characters-long";

    #[test]
    fn session_cookies_include_both_tokens_with_expected_ttl() {
        let headers = session_headers("access-token", "refresh-token", false);
        let cookies: Vec<&str> = headers
            .get_all(header::SET_COOKIE)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .collect();
        assert_eq!(cookies.len(), 2);

        let access = cookies
            .iter()
            .find(|cookie| cookie.starts_with("lightstar_access="))
            .expect("access cookie");
        assert!(access.contains("HttpOnly"));
        assert!(access.contains("SameSite=Strict"));
        assert!(access.contains("Max-Age=900"));

        let refresh = cookies
            .iter()
            .find(|cookie| cookie.starts_with("lightstar_refresh="))
            .expect("refresh cookie");
        assert!(refresh.contains("HttpOnly"));
        assert!(refresh.contains("Max-Age=604800"));
    }

    #[test]
    fn legacy_token_without_typ_defaults_to_access() {
        #[derive(Serialize)]
        struct LegacyClaims {
            sub: String,
            email: String,
            exp: i64,
            iat: i64,
        }

        let now = chrono_now();
        let token = encode(
            &Header::default(),
            &LegacyClaims {
                sub: "legacy-user".into(),
                email: "legacy@example.com".into(),
                iat: now,
                exp: now + 60,
            },
            &EncodingKey::from_secret(SECRET.as_bytes()),
        )
        .expect("legacy token");

        let decoded = decode_token(SECRET, &token).expect("decode legacy token");
        assert_eq!(decoded.typ, "access");
        assert_eq!(decoded.sub, "legacy-user");
    }

    #[test]
    fn refresh_token_cannot_be_used_as_access_token() {
        let token = issue_refresh_token(SECRET, "user-1", "user@example.com").expect("refresh token");
        assert!(authenticate_access(SECRET, &token).is_err());
    }
}
