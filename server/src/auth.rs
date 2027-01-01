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
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rand::RngCore;

use crate::error::{ApiError, ApiResult};
use crate::models::AccountStatus;
use crate::permissions::{self, Role};
use crate::repo;
use crate::session::SESSION_MAX_SECS;
use crate::state::AppState;

/// 会话 Cookie 的名称。
pub const SESSION_COOKIE: &str = "lightstar_session";

/// 当前登录用户及其授权快照。
///
/// 权限在每次请求时现算，不做缓存：管理员改权后，下一次请求立即生效。
#[derive(Debug, Clone)]
pub struct AuthUser {
    pub id: String,
    /// 当前会话的公开句柄（不是 Cookie 中的会话 ID）。
    pub session_id: String,
    pub role: Role,
    pub permissions: Vec<String>,
}

impl AuthUser {
    pub fn can(&self, permission: &str) -> bool {
        self.permissions.iter().any(|granted| granted == permission)
    }

    /// 缺少权限时统一返回 403，并在消息里点明缺的是哪一个，便于排查。
    pub fn require(&self, permission: &str) -> ApiResult<()> {
        if self.can(permission) {
            Ok(())
        } else {
            Err(ApiError::forbidden(format!("缺少权限：{permission}")))
        }
    }
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let sid = cookie_value(&parts.headers, SESSION_COOKIE)
            .ok_or_else(|| ApiError::unauthorized("请先登录"))?;
        match resolve_session(state, &sid).await? {
            ResolvedSession::Authenticated(user) => Ok(user),
            ResolvedSession::Expired => Err(ApiError::unauthorized("登录已过期，请重新登录")),
            ResolvedSession::AccountMissing => Err(ApiError::unauthorized("账户不存在")),
            ResolvedSession::Disabled => Err(disabled_account_error()),
        }
    }
}

/// 可选登录态：公开读取接口使用。
///
/// 无 Cookie、会话过期、账户不存在都按游客处理；禁用账户触发吊销后也按游客处理。
/// 会话存储故障仍返回错误，避免把基础设施异常伪装成普通游客访问。
#[derive(Debug, Clone)]
pub struct OptionalAuthUser(pub Option<AuthUser>);

impl FromRequestParts<AppState> for OptionalAuthUser {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let Some(sid) = cookie_value(&parts.headers, SESSION_COOKIE) else {
            return Ok(Self(None));
        };
        match resolve_session(state, &sid).await? {
            ResolvedSession::Authenticated(user) => Ok(Self(Some(user))),
            ResolvedSession::Expired
            | ResolvedSession::AccountMissing
            | ResolvedSession::Disabled => Ok(Self(None)),
        }
    }
}

enum ResolvedSession {
    Authenticated(AuthUser),
    Expired,
    AccountMissing,
    Disabled,
}

/// 解析会话并现算有效权限，供强制登录与可选登录态共用。
async fn resolve_session(state: &AppState, sid: &str) -> ApiResult<ResolvedSession> {
    // 会话不存在或已过期 → Expired；存储不可用 → 503；命中则滑动续期。
    let Some(session) = state.sessions.touch(sid).await? else {
        return Ok(ResolvedSession::Expired);
    };

    // 状态、角色、角色授权、个人覆盖一次取回。
    let Some(snapshot) = repo::authorization_snapshot(&state.db, &session.user_id).await? else {
        if let Err(err) = state.sessions.revoke(sid).await {
            tracing::error!(%err.message, "账户不存在时会话吊销失败");
        }
        return Ok(ResolvedSession::AccountMissing);
    };

    if snapshot.status.is_disabled() {
        // 禁用是全局动作：任意一个会话发现后，吊销该用户全部会话。
        if let Err(err) = state.sessions.revoke_user(&session.user_id).await {
            tracing::error!(%err.message, user = %session.user_id, "禁用账户时会话吊销失败");
        }
        return Ok(ResolvedSession::Disabled);
    }

    let permissions = permissions::effective_permissions(
        &snapshot.role_permissions,
        &snapshot.allows,
        &snapshot.denies,
    );

    Ok(ResolvedSession::Authenticated(AuthUser {
        id: session.user_id,
        session_id: session.handle,
        role: snapshot.role,
        permissions,
    }))
}

/// 生成一次性展示的随机密码（24 字节随机，base64url 后 32 字符）。
///
/// 只在两处使用：创建 super 账户、`reset-password` 命令。
pub fn generate_password() -> String {
    let mut buf = [0u8; 24];
    rand::rngs::OsRng.fill_bytes(&mut buf);
    URL_SAFE_NO_PAD.encode(buf)
}

/// 禁用账户的统一错误。未验证账户仍可正常使用，只是展示状态。
pub fn disabled_account_error() -> ApiError {
    ApiError::forbidden("账户已被禁用，请联系管理员")
}

pub fn ensure_account_enabled(status: AccountStatus) -> ApiResult<()> {
    if status.is_disabled() {
        return Err(disabled_account_error());
    }
    Ok(())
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

    #[test]
    fn disabled_account_is_rejected_but_unverified_is_allowed() {
        assert!(ensure_account_enabled(AccountStatus::Disabled).is_err());
        assert!(ensure_account_enabled(AccountStatus::Active).is_ok());
        assert!(ensure_account_enabled(AccountStatus::Unverified).is_ok());
    }

    /// 需要真实 PostgreSQL：
    /// `LIGHTSTAR_TEST_DATABASE_URL=postgres://... cargo test auth:: -- --nocapture`
    #[tokio::test]
    async fn disabled_account_blocks_requests_and_revokes_all_sessions() {
        let Ok(url) = std::env::var("LIGHTSTAR_TEST_DATABASE_URL") else {
            eprintln!("跳过 PostgreSQL 测试：未设置 LIGHTSTAR_TEST_DATABASE_URL");
            return;
        };
        let db = crate::db::Db::connect(&url)
            .await
            .expect("连接测试数据库失败");
        db.migrate().await.expect("执行迁移失败");

        let email = format!("auth-test-{}@example.com", uuid::Uuid::new_v4());
        let user = repo::create_user(&db, &email, "auth-test", None)
            .await
            .unwrap();
        assert_eq!(user.account_status(), AccountStatus::Unverified);

        let sessions = std::sync::Arc::new(crate::session::SessionStore::new());
        let state = AppState {
            db: db.clone(),
            flows: std::sync::Arc::new(crate::flow::FlowStore::new()),
            sessions: sessions.clone(),
            login_limiter: crate::login_limit::LoginLimiter::memory(),
            content_limiter: crate::content_limit::ContentLimiter::memory(),
            cookie_secure: false,
            mailer: Some(std::sync::Arc::new(crate::mailer::Mailer::new())),
            mail_settings_key: None,
            rp_id: "localhost".to_string(),
            rp_name: "LightStar 测试".to_string(),
            allowed_origins: vec!["http://localhost:5173".to_string()],
        };

        let sid = crate::session::new_session_id();
        let second_sid = crate::session::new_session_id();
        sessions.create(&sid, &user.id, "测试设备 A").await.unwrap();
        sessions
            .create(&second_sid, &user.id, "测试设备 B")
            .await
            .unwrap();

        // 未验证账户可以正常通过认证。
        let mut parts = axum::http::Request::builder()
            .header(
                axum::http::header::COOKIE,
                format!("{SESSION_COOKIE}={sid}"),
            )
            .body(())
            .unwrap()
            .into_parts()
            .0;
        let current = AuthUser::from_request_parts(&mut parts, &state)
            .await
            .expect("未验证账户应可登录");
        assert_eq!(current.id, user.id);

        sqlx::query("UPDATE app_users SET status = 'disabled' WHERE id = $1::uuid")
            .bind(&user.id)
            .execute(db.pool())
            .await
            .unwrap();

        let mut parts = axum::http::Request::builder()
            .header(
                axum::http::header::COOKIE,
                format!("{SESSION_COOKIE}={sid}"),
            )
            .body(())
            .unwrap()
            .into_parts()
            .0;
        let err = AuthUser::from_request_parts(&mut parts, &state)
            .await
            .expect_err("禁用账户必须被拒绝");
        assert_eq!(err.status, axum::http::StatusCode::FORBIDDEN);

        // 任意一个会话发现禁用后，该用户全部会话都应被吊销。
        assert!(sessions.touch(&sid).await.unwrap().is_none());
        assert!(sessions.touch(&second_sid).await.unwrap().is_none());

        // 直接 UPDATE 状态会触发状态变更审计；审计表无外键，测试需手动清。
        sqlx::query("DELETE FROM audit_logs WHERE actor_id = $1 OR target_id = $1")
            .bind(&user.id)
            .execute(db.pool())
            .await
            .unwrap();
        repo::delete_user(&db, &user.id).await.unwrap();
    }
}
