//! 账户与通行密钥共用的会话辅助逻辑。

use axum::http::header::USER_AGENT;
use axum::http::HeaderMap;

use crate::auth;
use crate::error::{ApiError, ApiResult};
use crate::models::{PublicUser, SessionResponse, UserRow};
use crate::permissions::{self, Role};
use crate::repo;
use crate::session;
use crate::state::AppState;

/// 校验并规范化 UUID 路径/查询/请求体字段；非法值统一返回 400。
pub(super) fn parse_uuid_field(raw: &str, field: &str) -> ApiResult<String> {
    let trimmed = raw.trim();
    uuid::Uuid::parse_str(trimmed)
        .map(|id| id.to_string())
        .map_err(|_| ApiError::bad_request(format!("{field} 格式不正确")))
}

/// 审计写入失败只记错误日志，不回滚已经成功的业务操作。
pub(super) async fn audit_best_effort(
    state: &AppState,
    actor_id: &str,
    event: &str,
    target_id: &str,
    detail: serde_json::Value,
) {
    if let Err(err) = repo::audit(&state.db, Some(actor_id), event, Some(target_id), detail).await {
        tracing::error!(
            error = %err.message,
            actor = %actor_id,
            event,
            target = %target_id,
            "写入审计日志失败"
        );
    }
}

/// 邮箱规范化，供注册/资料修改/管理端共用。
pub fn normalize_email_shared(raw: &str) -> ApiResult<String> {
    let email = raw.trim().to_lowercase();
    let valid = email.len() >= 5
        && email.len() <= 254
        && email.contains('@')
        && email
            .split('@')
            .nth(1)
            .map(|d| d.contains('.'))
            .unwrap_or(false);
    if !valid {
        return Err(ApiError::bad_request("请输入有效的邮箱地址"));
    }
    Ok(email)
}

/// 读取用户的角色与最终有效权限。
///
/// 用户不存在时按最小权限返回，避免调用方在这里额外处理 `Option`。
async fn authorization_of(state: &AppState, user_id: &str) -> ApiResult<(Role, Vec<String>)> {
    let Some(snapshot) = repo::authorization_snapshot(&state.db, user_id).await? else {
        return Ok((Role::User, Vec::new()));
    };
    let role = snapshot.role;
    let permissions = permissions::effective_permissions(
        &snapshot.role_permissions,
        &snapshot.allows,
        &snapshot.denies,
    );
    Ok((role, permissions))
}

pub(super) async fn build_session(state: &AppState, user: UserRow) -> ApiResult<SessionResponse> {
    let passkeys = repo::count_passkeys(&state.db, &user.id).await?;
    let (role, permissions) = authorization_of(state, &user.id).await?;
    Ok(SessionResponse {
        user: PublicUser::from_row(&user, passkeys, role, permissions),
    })
}

/// 构造对外用户视图，保证 `role` / `permissions` 与实际授权一致。
pub(super) async fn public_user(state: &AppState, user: &UserRow) -> ApiResult<PublicUser> {
    let passkeys = repo::count_passkeys(&state.db, &user.id).await?;
    let (role, permissions) = authorization_of(state, &user.id).await?;
    Ok(PublicUser::from_row(user, passkeys, role, permissions))
}

/// 从 User-Agent 解析一个可读的设备描述（只保存解析结果，不保存原始 UA）。
fn device_label(headers: &HeaderMap) -> String {
    let ua = headers
        .get(USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();

    let os = if ua.contains("iPhone") {
        "iPhone"
    } else if ua.contains("iPad") {
        "iPad"
    } else if ua.contains("Android") {
        "Android"
    } else if ua.contains("Windows") {
        "Windows"
    } else if ua.contains("Mac OS X") || ua.contains("Macintosh") {
        "macOS"
    } else if ua.contains("Linux") {
        "Linux"
    } else {
        ""
    };

    // 顺序重要：Edge / Opera 的 UA 也包含 Chrome。
    let browser = if ua.contains("Edg/") {
        "Edge"
    } else if ua.contains("OPR/") || ua.contains("Opera") {
        "Opera"
    } else if ua.contains("Firefox/") {
        "Firefox"
    } else if ua.contains("Chrome/") || ua.contains("CriOS/") {
        "Chrome"
    } else if ua.contains("Safari/") {
        "Safari"
    } else {
        ""
    };

    match (browser.is_empty(), os.is_empty()) {
        (false, false) => format!("{browser} · {os}"),
        (false, true) => browser.to_string(),
        (true, false) => os.to_string(),
        (true, true) => "未知设备".to_string(),
    }
}

/// 为用户建立服务端会话，返回需要下发的 Set-Cookie 响应头。
pub(super) async fn start_session(
    state: &AppState,
    user_id: &str,
    headers: &HeaderMap,
) -> ApiResult<HeaderMap> {
    let sid = session::new_session_id();
    let device = device_label(headers);
    state.sessions.create(&sid, user_id, &device).await?;
    Ok(auth::session_cookie(&sid, state.cookie_secure))
}
