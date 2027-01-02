//! 好友接口：申请 / 接受 / 拒绝 / 撤销、好友列表、黑名单、隐私设置。
//!
//! 全部接口需要 `friend:manage`；列表仅返回 `{ id, display_name }`，
//! 不暴露邮箱等敏感字段。接受好友申请时同一事务内补齐双向关注。

use std::time::Duration;

use axum::extract::{Path, Query, State};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use super::common::{decode_time_cursor, encode_time_cursor, parse_page_limit, parse_uuid_field};
use super::posts::check_content_limit;
use crate::auth::AuthUser;
use crate::content;
use crate::error::{ApiError, ApiResult};
use crate::models::UserRow;
use crate::permissions;
use crate::repo::{self, CreateRequestOutcome, FriendRelationshipRow, FriendRequestItemRow};
use crate::state::AppState;

const REQUEST_RATE_LIMIT: u32 = 20;
const REQUEST_RATE_WINDOW: Duration = Duration::from_secs(10 * 60);

fn request_unavailable() -> ApiError {
    ApiError::forbidden("暂时无法向该用户发送好友申请")
}

#[derive(Debug, Deserialize)]
pub struct PaginationQuery {
    pub limit: Option<String>,
    pub cursor: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct RequestListQuery {
    pub direction: Option<String>,
    pub limit: Option<String>,
    pub cursor: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateRequestBody {
    pub user_id: String,
    #[serde(default)]
    pub message: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateSettingsBody {
    pub request_policy: String,
}

fn parse_cursor(raw: Option<&str>) -> ApiResult<Option<(String, String)>> {
    raw.map(str::trim)
        .filter(|value| !value.is_empty())
        .map(decode_time_cursor)
        .transpose()
}

fn cursor_ref(cursor: &Option<(String, String)>) -> Option<(&str, &str)> {
    cursor
        .as_ref()
        .map(|(time, id)| (time.as_str(), id.as_str()))
}

fn user_view(id: &str, display_name: &str) -> Value {
    json!({ "id": id, "display_name": display_name })
}

fn relationship_view(
    row: &FriendRelationshipRow,
    viewer_id: &str,
    other_id: &str,
    other_name: &str,
) -> Value {
    let direction = if row.requester_id == viewer_id {
        "outgoing"
    } else {
        "incoming"
    };
    json!({
        "relationship_id": row.id,
        "status": row.status,
        "direction": direction,
        "user": user_view(other_id, other_name),
        "message": row.request_message,
        "created_at": row.created_at,
        "updated_at": row.updated_at,
    })
}

fn friend_view(row: &FriendRelationshipRow, other_id: &str, other_name: &str) -> Value {
    json!({
        "relationship_id": row.id,
        "user": user_view(other_id, other_name),
        "since": row.responded_at,
    })
}

async fn other_user_name(state: &AppState, user_id: &str) -> ApiResult<String> {
    let Some(user) = repo::user_by_id(&state.db, user_id).await? else {
        return Err(ApiError::not_found("用户不存在"));
    };
    Ok(user.display_name)
}

/// 检查目标用户是否可被添加好友（存在、未禁用、具备 friend:manage、隐私允许）。
async fn ensure_request_target(state: &AppState, target_id: &str) -> ApiResult<UserRow> {
    let Some(target) = repo::user_by_id(&state.db, target_id).await? else {
        return Err(ApiError::not_found("用户不存在"));
    };
    if target.account_status().is_disabled() {
        return Err(request_unavailable());
    }
    let Some(snapshot) = repo::authorization_snapshot(&state.db, target_id).await? else {
        return Err(request_unavailable());
    };
    let effective = permissions::effective_permissions(
        &snapshot.role_permissions,
        &snapshot.allows,
        &snapshot.denies,
    );
    if !effective
        .iter()
        .any(|permission| permission == permissions::FRIEND_MANAGE)
    {
        return Err(request_unavailable());
    }
    if repo::request_policy(&state.db, target_id).await? == "nobody" {
        return Err(request_unavailable());
    }
    Ok(target)
}

/// 汇总计数与隐私策略。
pub async fn friend_summary(
    State(state): State<AppState>,
    user: AuthUser,
) -> ApiResult<Json<Value>> {
    user.require(permissions::FRIEND_MANAGE)?;
    let summary = repo::summary(&state.db, &user.id).await?;
    Ok(Json(json!({
        "friends": summary.friends,
        "incoming": summary.incoming,
        "outgoing": summary.outgoing,
        "blocks": summary.blocks,
        "request_policy": summary.request_policy,
    })))
}

/// 好友列表，游标分页。
pub async fn list_friends(
    State(state): State<AppState>,
    user: AuthUser,
    Query(query): Query<PaginationQuery>,
) -> ApiResult<Json<Value>> {
    user.require(permissions::FRIEND_MANAGE)?;
    let limit = parse_page_limit(query.limit.as_deref())?;
    let cursor = parse_cursor(query.cursor.as_deref())?;
    let mut rows = repo::list_friends(&state.db, &user.id, cursor_ref(&cursor), limit + 1).await?;
    let next_cursor = if rows.len() > limit as usize {
        rows.truncate(limit as usize);
        rows.last()
            .map(|last| encode_time_cursor(&last.updated_at_exact, &last.relationship_id))
    } else {
        None
    };
    let friends: Vec<Value> = rows
        .into_iter()
        .map(|row| {
            json!({
                "relationship_id": row.relationship_id,
                "user": user_view(&row.user_id, &row.display_name),
                "since": row.since,
            })
        })
        .collect();
    Ok(Json(
        json!({ "friends": friends, "next_cursor": next_cursor }),
    ))
}

/// 待处理申请列表（收到 / 发出）。
pub async fn list_friend_requests(
    State(state): State<AppState>,
    user: AuthUser,
    Query(query): Query<RequestListQuery>,
) -> ApiResult<Json<Value>> {
    user.require(permissions::FRIEND_MANAGE)?;
    let incoming = match query
        .direction
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        None | Some("incoming") => true,
        Some("outgoing") => false,
        Some(_) => {
            return Err(ApiError::bad_request(
                "direction 只支持 incoming 或 outgoing",
            ))
        }
    };
    let limit = parse_page_limit(query.limit.as_deref())?;
    let cursor = parse_cursor(query.cursor.as_deref())?;
    let mut rows = repo::list_requests(
        &state.db,
        &user.id,
        incoming,
        cursor_ref(&cursor),
        limit + 1,
    )
    .await?;
    let next_cursor = if rows.len() > limit as usize {
        rows.truncate(limit as usize);
        rows.last()
            .map(|last| encode_time_cursor(&last.updated_at_exact, &last.relationship_id))
    } else {
        None
    };
    let requests: Vec<Value> = rows.into_iter().map(request_item_view).collect();
    Ok(Json(
        json!({ "requests": requests, "next_cursor": next_cursor }),
    ))
}

fn request_item_view(row: FriendRequestItemRow) -> Value {
    json!({
        "relationship_id": row.relationship_id,
        "user": user_view(&row.user_id, &row.display_name),
        "message": row.message,
        "created_at": row.created_at,
    })
}

/// 我拉黑的人列表。
pub async fn list_friend_blocks(
    State(state): State<AppState>,
    user: AuthUser,
    Query(query): Query<PaginationQuery>,
) -> ApiResult<Json<Value>> {
    user.require(permissions::FRIEND_MANAGE)?;
    let limit = parse_page_limit(query.limit.as_deref())?;
    let cursor = parse_cursor(query.cursor.as_deref())?;
    let mut rows = repo::list_blocks(&state.db, &user.id, cursor_ref(&cursor), limit + 1).await?;
    let next_cursor = if rows.len() > limit as usize {
        rows.truncate(limit as usize);
        rows.last()
            .map(|last| encode_time_cursor(&last.updated_at_exact, &last.relationship_id))
    } else {
        None
    };
    let blocks: Vec<Value> = rows
        .into_iter()
        .map(|row| {
            json!({
                "user": user_view(&row.user_id, &row.display_name),
                "blocked_at": row.blocked_at,
            })
        })
        .collect();
    Ok(Json(
        json!({ "blocks": blocks, "next_cursor": next_cursor }),
    ))
}

/// 与目标用户的好友关系状态。
pub async fn friend_status(
    State(state): State<AppState>,
    user: AuthUser,
    Path(uid): Path<String>,
) -> ApiResult<Json<Value>> {
    user.require(permissions::FRIEND_MANAGE)?;
    let target_id = parse_uuid_field(&uid, "用户 ID")?;
    if target_id == user.id {
        return Ok(Json(json!({ "status": "self", "relationship_id": null })));
    }
    if repo::user_by_id(&state.db, &target_id).await?.is_none() {
        return Err(ApiError::not_found("用户不存在"));
    }
    let Some(row) = repo::relationship_by_pair(&state.db, &user.id, &target_id).await? else {
        return Ok(Json(json!({ "status": "none", "relationship_id": null })));
    };
    let (status, relationship_id) = match row.status.as_str() {
        "accepted" => ("friends", Some(row.id)),
        "pending" if row.requester_id == user.id => ("outgoing_pending", Some(row.id)),
        "pending" => ("incoming_pending", Some(row.id)),
        "blocked" if row.requester_id == user.id => ("blocked_by_me", Some(row.id)),
        "blocked" => ("none", None),
        _ => ("none", None),
    };
    Ok(Json(json!({
        "status": status,
        "relationship_id": relationship_id,
    })))
}

/// 发送好友申请（直接申请；反向 pending 自动接受；接受时自动互关在 repo 事务内完成）。
pub async fn create_friend_request(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<CreateRequestBody>,
) -> ApiResult<Json<Value>> {
    user.require(permissions::FRIEND_MANAGE)?;
    let target_id = parse_uuid_field(&body.user_id, "用户 ID")?;
    if target_id == user.id {
        return Err(ApiError::bad_request("不能添加自己为好友"));
    }
    let target = ensure_request_target(&state, &target_id).await?;
    let message = content::normalize_optional_text(body.message.as_deref(), "好友申请附言", 120)?;
    check_content_limit(
        &state,
        &user,
        "friend-request",
        REQUEST_RATE_LIMIT,
        REQUEST_RATE_WINDOW,
        "发送好友申请过于频繁",
    )
    .await?;

    match repo::create_request(&state.db, &user.id, &target.id, message.as_deref()).await? {
        CreateRequestOutcome::Pending(row) | CreateRequestOutcome::Accepted(row) => {
            let status = row.status.clone();
            Ok(Json(json!({
                "status": status,
                "relationship": relationship_view(&row, &user.id, &target.id, &target.display_name),
            })))
        }
        CreateRequestOutcome::Cooldown { retry_after } => Err(ApiError::too_many_requests_after(
            "暂时无法发送好友申请，请稍后再试",
            retry_after.max(1),
        )),
    }
}

/// 接受好友申请（同一事务补齐双向关注）。
pub async fn accept_friend_request(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    user.require(permissions::FRIEND_MANAGE)?;
    let relationship_id = parse_uuid_field(&id, "申请 ID")?;
    let row = repo::accept_request(&state.db, &user.id, &relationship_id).await?;
    let other_id = if row.requester_id == user.id {
        &row.addressee_id
    } else {
        &row.requester_id
    };
    let other_name = other_user_name(&state, other_id).await?;
    Ok(Json(json!({
        "friend": friend_view(&row, other_id, &other_name),
    })))
}

/// 拒绝好友申请。
pub async fn decline_friend_request(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    user.require(permissions::FRIEND_MANAGE)?;
    let relationship_id = parse_uuid_field(&id, "申请 ID")?;
    repo::decline_request(&state.db, &user.id, &relationship_id).await?;
    Ok(Json(json!({ "ok": true })))
}

/// 撤销自己发出的待处理申请。
pub async fn cancel_friend_request(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    user.require(permissions::FRIEND_MANAGE)?;
    let relationship_id = parse_uuid_field(&id, "申请 ID")?;
    repo::cancel_request(&state.db, &user.id, &relationship_id).await?;
    Ok(Json(json!({ "ok": true })))
}

/// 删除好友关系（保留互相关注）。
pub async fn remove_friend(
    State(state): State<AppState>,
    user: AuthUser,
    Path(uid): Path<String>,
) -> ApiResult<Json<Value>> {
    user.require(permissions::FRIEND_MANAGE)?;
    let target_id = parse_uuid_field(&uid, "用户 ID")?;
    repo::remove_friend(&state.db, &user.id, &target_id).await?;
    Ok(Json(json!({ "ok": true })))
}

/// 拉黑：目标存在即可（包括 disabled），解除好友并删除双向关注。
pub async fn block_user(
    State(state): State<AppState>,
    user: AuthUser,
    Path(uid): Path<String>,
) -> ApiResult<Json<Value>> {
    user.require(permissions::FRIEND_MANAGE)?;
    let target_id = parse_uuid_field(&uid, "用户 ID")?;
    if target_id == user.id {
        return Err(ApiError::bad_request("不能拉黑自己"));
    }
    if repo::user_by_id(&state.db, &target_id).await?.is_none() {
        return Err(ApiError::not_found("用户不存在"));
    }
    repo::block_user(&state.db, &user.id, &target_id).await?;
    Ok(Json(json!({ "ok": true })))
}

/// 解除拉黑（仅拉黑方本人）。
pub async fn unblock_user(
    State(state): State<AppState>,
    user: AuthUser,
    Path(uid): Path<String>,
) -> ApiResult<Json<Value>> {
    user.require(permissions::FRIEND_MANAGE)?;
    let target_id = parse_uuid_field(&uid, "用户 ID")?;
    if target_id == user.id {
        return Err(ApiError::bad_request("不能解除对自己的拉黑"));
    }
    repo::unblock_user(&state.db, &user.id, &target_id).await?;
    Ok(Json(json!({ "ok": true })))
}

/// 读取好友申请隐私设置。
pub async fn get_friend_settings(
    State(state): State<AppState>,
    user: AuthUser,
) -> ApiResult<Json<Value>> {
    user.require(permissions::FRIEND_MANAGE)?;
    let policy = repo::request_policy(&state.db, &user.id).await?;
    Ok(Json(json!({ "request_policy": policy })))
}

/// 更新好友申请隐私设置。
pub async fn update_friend_settings(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<UpdateSettingsBody>,
) -> ApiResult<Json<Value>> {
    user.require(permissions::FRIEND_MANAGE)?;
    let policy = body.request_policy.trim();
    if !matches!(policy, "everyone" | "nobody") {
        return Err(ApiError::bad_request(
            "request_policy 只支持 everyone 或 nobody",
        ));
    }
    let updated = repo::update_request_policy(&state.db, &user.id, policy).await?;
    Ok(Json(json!({ "request_policy": updated })))
}
