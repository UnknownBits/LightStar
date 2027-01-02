//! 账户与通行密钥共用的会话辅助逻辑。

use axum::http::header::USER_AGENT;
use axum::http::HeaderMap;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use uuid::Uuid;

use crate::auth;
use crate::error::{ApiError, ApiResult};
use crate::models::{PublicUser, SessionResponse, UserRow};
use crate::permissions::{self, Role};
use crate::repo;
use crate::session;
use crate::state::AppState;

/// 社交列表通用分页大小：默认 30，最大 100。
pub(super) fn parse_page_limit(raw: Option<&str>) -> ApiResult<i64> {
    let Some(value) = raw.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(30);
    };
    let parsed: i64 = value
        .parse()
        .map_err(|_| ApiError::bad_request("limit 必须是整数"))?;
    if parsed < 1 {
        return Err(ApiError::bad_request("limit 必须大于 0"));
    }
    Ok(parsed.min(100))
}

fn invalid_time_cursor() -> ApiError {
    ApiError::bad_request("分页游标无效")
}

pub(super) fn valid_cursor_time(value: &str) -> bool {
    if value.len() != 27 {
        return false;
    }
    let bytes = value.as_bytes();
    for (index, ch) in bytes.iter().enumerate() {
        let ok = match index {
            4 | 7 => *ch == b'-',
            10 => *ch == b'T',
            13 | 16 => *ch == b':',
            19 => *ch == b'.',
            26 => *ch == b'Z',
            _ => ch.is_ascii_digit(),
        };
        if !ok {
            return false;
        }
    }
    let parse = |range: std::ops::Range<usize>| value[range].parse::<u32>().ok();
    let (Some(year), Some(month), Some(day), Some(hour), Some(minute), Some(second)) = (
        parse(0..4),
        parse(5..7),
        parse(8..10),
        parse(11..13),
        parse(14..16),
        parse(17..19),
    ) else {
        return false;
    };
    if year == 0 || hour > 23 || minute > 59 || second > 59 {
        return false;
    }
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let max_day = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if leap {
                29
            } else {
                28
            }
        }
        _ => return false,
    };
    day >= 1 && day <= max_day
}

/// 编码社交列表游标：base64url(`<精确 UTC 时间>|<uuid>`)，配套 `(时间, id)` 复合排序。
pub(super) fn encode_time_cursor(time: &str, id: &str) -> String {
    URL_SAFE_NO_PAD.encode(format!("{time}|{id}").as_bytes())
}

/// 解码并校验社交列表游标。
pub(super) fn decode_time_cursor(raw: &str) -> ApiResult<(String, String)> {
    let bytes = URL_SAFE_NO_PAD
        .decode(raw.trim())
        .map_err(|_| invalid_time_cursor())?;
    let text = String::from_utf8(bytes).map_err(|_| invalid_time_cursor())?;
    let Some((time, id)) = text.split_once('|') else {
        return Err(invalid_time_cursor());
    };
    if !valid_cursor_time(time) {
        return Err(invalid_time_cursor());
    }
    let id = Uuid::parse_str(id)
        .map_err(|_| invalid_time_cursor())?
        .to_string();
    Ok((time.to_string(), id))
}

/// 解析可选的社交列表游标参数（空值视为未提供）。
pub(super) fn parse_time_cursor(raw: Option<&str>) -> ApiResult<Option<(String, String)>> {
    raw.map(str::trim)
        .filter(|value| !value.is_empty())
        .map(decode_time_cursor)
        .transpose()
}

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

/// 判断用户当前是否具备某项有效权限。
pub(super) async fn user_has_permission(
    state: &AppState,
    user_id: &str,
    permission: &str,
) -> ApiResult<bool> {
    let (_, permissions) = authorization_of(state, user_id).await?;
    Ok(permissions.iter().any(|granted| granted == permission))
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
