//! 关注接口：单向关注 / 取关、关系状态、关注与粉丝列表。
//!
//! 关注只需登录（`AuthUser`），不要求 `friend:manage`；
//! 禁用账户在认证层即被拒绝，无法执行关注操作，但可被拉黑 / 取关。

use std::time::Duration;

use axum::extract::{Path, Query, State};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use super::common::{decode_time_cursor, encode_time_cursor, parse_page_limit, parse_uuid_field};
use super::posts::check_content_limit;
use crate::auth::AuthUser;
use crate::error::{ApiError, ApiResult};
use crate::repo;
use crate::state::AppState;

const FOLLOW_RATE_LIMIT: u32 = 60;
const FOLLOW_RATE_WINDOW: Duration = Duration::from_secs(10 * 60);

fn unavailable() -> ApiError {
    ApiError::forbidden("暂时无法关注该用户")
}

#[derive(Debug, Deserialize)]
pub struct FollowListQuery {
    pub limit: Option<String>,
    pub cursor: Option<String>,
}

fn parse_cursor(raw: Option<&str>) -> ApiResult<Option<(String, String)>> {
    raw.map(str::trim)
        .filter(|value| !value.is_empty())
        .map(decode_time_cursor)
        .transpose()
}

/// 关注用户；幂等。
pub async fn follow_user(
    State(state): State<AppState>,
    user: AuthUser,
    Path(uid): Path<String>,
) -> ApiResult<Json<Value>> {
    let target_id = parse_uuid_field(&uid, "用户 ID")?;
    if target_id == user.id {
        return Err(ApiError::bad_request("不能关注自己"));
    }
    let Some(target) = repo::user_by_id(&state.db, &target_id).await? else {
        return Err(ApiError::not_found("用户不存在"));
    };
    if target.account_status().is_disabled() {
        return Err(unavailable());
    }
    check_content_limit(
        &state,
        &user,
        "follow",
        FOLLOW_RATE_LIMIT,
        FOLLOW_RATE_WINDOW,
        "关注操作过于频繁",
    )
    .await?;
    repo::follow(&state.db, &user.id, &target_id).await?;
    Ok(Json(json!({ "ok": true })))
}

/// 取消关注；若双方是好友返回 409（必须先删除好友）。
pub async fn unfollow_user(
    State(state): State<AppState>,
    user: AuthUser,
    Path(uid): Path<String>,
) -> ApiResult<Json<Value>> {
    let target_id = parse_uuid_field(&uid, "用户 ID")?;
    if target_id == user.id {
        return Err(ApiError::bad_request("不能取消关注自己"));
    }
    if repo::user_by_id(&state.db, &target_id).await?.is_none() {
        return Err(ApiError::not_found("用户不存在"));
    }
    check_content_limit(
        &state,
        &user,
        "follow",
        FOLLOW_RATE_LIMIT,
        FOLLOW_RATE_WINDOW,
        "关注操作过于频繁",
    )
    .await?;
    repo::unfollow(&state.db, &user.id, &target_id).await?;
    Ok(Json(json!({ "ok": true })))
}

/// 当前用户与目标用户的关注关系状态。
pub async fn follow_status(
    State(state): State<AppState>,
    user: AuthUser,
    Path(uid): Path<String>,
) -> ApiResult<Json<Value>> {
    let target_id = parse_uuid_field(&uid, "用户 ID")?;
    if target_id != user.id && repo::user_by_id(&state.db, &target_id).await?.is_none() {
        return Err(ApiError::not_found("用户不存在"));
    }
    let status = repo::follow_status(&state.db, &user.id, &target_id).await?;
    Ok(Json(json!({
        "following": status.following,
        "followed_by": status.followed_by,
        "mutual": status.mutual,
    })))
}

fn build_user_list(mut rows: Vec<repo::FollowUserRow>, limit: i64) -> Value {
    let next_cursor = if rows.len() > limit as usize {
        rows.truncate(limit as usize);
        rows.last()
            .map(|last| encode_time_cursor(&last.created_at_exact, &last.id))
    } else {
        None
    };
    let users: Vec<Value> = rows
        .into_iter()
        .map(|row| json!({ "id": row.id, "display_name": row.display_name }))
        .collect();
    json!({ "users": users, "next_cursor": next_cursor })
}

/// 目标用户的粉丝列表（需登录）。
pub async fn list_followers(
    State(state): State<AppState>,
    _user: AuthUser,
    Path(uid): Path<String>,
    Query(query): Query<FollowListQuery>,
) -> ApiResult<Json<Value>> {
    let user_id = parse_uuid_field(&uid, "用户 ID")?;
    if repo::user_by_id(&state.db, &user_id).await?.is_none() {
        return Err(ApiError::not_found("用户不存在"));
    }
    let limit = parse_page_limit(query.limit.as_deref())?;
    let cursor = parse_cursor(query.cursor.as_deref())?;
    let cursor_ref = cursor
        .as_ref()
        .map(|(time, id)| (time.as_str(), id.as_str()));
    let rows = repo::list_followers(&state.db, &user_id, cursor_ref, limit + 1).await?;
    Ok(Json(build_user_list(rows, limit)))
}

/// 目标用户的关注列表（需登录）。
pub async fn list_following(
    State(state): State<AppState>,
    _user: AuthUser,
    Path(uid): Path<String>,
    Query(query): Query<FollowListQuery>,
) -> ApiResult<Json<Value>> {
    let user_id = parse_uuid_field(&uid, "用户 ID")?;
    if repo::user_by_id(&state.db, &user_id).await?.is_none() {
        return Err(ApiError::not_found("用户不存在"));
    }
    let limit = parse_page_limit(query.limit.as_deref())?;
    let cursor = parse_cursor(query.cursor.as_deref())?;
    let cursor_ref = cursor
        .as_ref()
        .map(|(time, id)| (time.as_str(), id.as_str()));
    let rows = repo::list_following(&state.db, &user_id, cursor_ref, limit + 1).await?;
    Ok(Json(build_user_list(rows, limit)))
}
