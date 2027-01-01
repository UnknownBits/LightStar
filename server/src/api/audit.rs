//! 审计日志只读查询接口。
//!
//! `GET /api/admin/audit-logs` 需要 `audit:read`（迁移 0007 授予 admin，super 继承）：
//! - `event`：精确匹配事件名；
//! - `user_id`：匹配 `actor_id` 或 `target_id`（UUID）；
//! - `limit`：默认 30，最大 100；
//! - `cursor`：上一页最后一条的 id，按 `id DESC` 向前翻页。

use axum::extract::{Query, State};
use axum::Json;
use serde::{Deserialize, Serialize};

use super::common::parse_uuid_field;
use crate::auth::AuthUser;
use crate::error::{ApiError, ApiResult};
use crate::permissions;
use crate::repo;
use crate::state::AppState;

const DEFAULT_LIMIT: i64 = 30;
const MAX_LIMIT: i64 = 100;

#[derive(Debug, Deserialize)]
pub struct ListAuditLogsQuery {
    pub event: Option<String>,
    pub user_id: Option<String>,
    pub limit: Option<String>,
    pub cursor: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct AuditLogView {
    pub id: i64,
    pub created_at: String,
    pub actor_id: Option<String>,
    pub event: String,
    pub target_id: Option<String>,
    pub detail: serde_json::Value,
}

impl From<repo::AuditLogRow> for AuditLogView {
    fn from(row: repo::AuditLogRow) -> Self {
        Self {
            id: row.id,
            created_at: row.created_at,
            actor_id: row.actor_id,
            event: row.event,
            target_id: row.target_id,
            detail: row.detail,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct AuditLogListResponse {
    pub logs: Vec<AuditLogView>,
    pub next_cursor: Option<String>,
}

fn parse_event(raw: Option<&str>) -> ApiResult<Option<String>> {
    let Some(value) = raw.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    if value.len() > 64
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
    {
        return Err(ApiError::bad_request(
            "event 只能由小写字母、数字和下划线组成，最长 64 个字符",
        ));
    }
    Ok(Some(value.to_string()))
}

fn parse_user_id(raw: Option<&str>) -> ApiResult<Option<String>> {
    match raw.map(str::trim).filter(|value| !value.is_empty()) {
        None => Ok(None),
        Some(value) => Ok(Some(parse_uuid_field(value, "user_id")?)),
    }
}

fn parse_limit(raw: Option<&str>) -> ApiResult<i64> {
    let Some(value) = raw.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(DEFAULT_LIMIT);
    };
    let parsed: i64 = value
        .parse()
        .map_err(|_| ApiError::bad_request("limit 必须是整数"))?;
    if parsed < 1 {
        return Err(ApiError::bad_request("limit 必须大于 0"));
    }
    Ok(parsed.min(MAX_LIMIT))
}

fn parse_cursor(raw: Option<&str>) -> ApiResult<Option<i64>> {
    let Some(value) = raw.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    let parsed: i64 = value
        .parse()
        .map_err(|_| ApiError::bad_request("分页游标无效"))?;
    if parsed < 1 {
        return Err(ApiError::bad_request("分页游标无效"));
    }
    Ok(Some(parsed))
}

/// 只读查询审计日志，按事件与用户筛选，按 id 倒序游标分页。
pub async fn list_audit_logs(
    State(state): State<AppState>,
    user: AuthUser,
    Query(query): Query<ListAuditLogsQuery>,
) -> ApiResult<Json<AuditLogListResponse>> {
    user.require(permissions::AUDIT_READ)?;

    let event = parse_event(query.event.as_deref())?;
    let user_id = parse_user_id(query.user_id.as_deref())?;
    let cursor = parse_cursor(query.cursor.as_deref())?;
    let limit = parse_limit(query.limit.as_deref())?;

    let mut rows = repo::list_audit_logs(
        &state.db,
        event.as_deref(),
        user_id.as_deref(),
        cursor,
        limit + 1,
    )
    .await?;

    let next_cursor = if rows.len() > limit as usize {
        rows.truncate(limit as usize);
        rows.last().map(|row| row.id.to_string())
    } else {
        None
    };
    let logs = rows.into_iter().map(AuditLogView::from).collect();

    Ok(Json(AuditLogListResponse { logs, next_cursor }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_event_user_limit_and_cursor() {
        assert_eq!(parse_event(None).unwrap(), None);
        assert_eq!(parse_event(Some("   ")).unwrap(), None);
        assert_eq!(
            parse_event(Some(" passkey_counter_regression "))
                .unwrap()
                .as_deref(),
            Some("passkey_counter_regression")
        );
        assert!(parse_event(Some("Bad-Event")).is_err());
        assert!(parse_event(Some(&"a".repeat(65))).is_err());

        assert_eq!(parse_user_id(None).unwrap(), None);
        let uid = "11111111-2222-3333-4444-555555555555";
        assert_eq!(parse_user_id(Some(uid)).unwrap().as_deref(), Some(uid));
        assert!(parse_user_id(Some("not-a-uuid")).is_err());

        assert_eq!(parse_limit(None).unwrap(), DEFAULT_LIMIT);
        assert_eq!(parse_limit(Some("500")).unwrap(), MAX_LIMIT);
        assert!(parse_limit(Some("0")).is_err());
        assert!(parse_limit(Some("abc")).is_err());

        assert_eq!(parse_cursor(None).unwrap(), None);
        assert_eq!(parse_cursor(Some("42")).unwrap(), Some(42));
        assert!(parse_cursor(Some("0")).is_err());
        assert!(parse_cursor(Some("-1")).is_err());
        assert!(parse_cursor(Some("abc")).is_err());
    }
}
