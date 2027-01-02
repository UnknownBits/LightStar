//! 健康检查、用户列表与用户主页。

use axum::extract::{Path, State};
use axum::Json;
use serde_json::{json, Value};

use crate::auth::AuthUser;
use crate::error::ApiResult;
use crate::permissions;
use crate::repo;
use crate::state::AppState;

/// 列出用户：需要 `user:read`；邮箱是否可见由 `user:email:read` 决定。
pub async fn list_users(State(state): State<AppState>, user: AuthUser) -> ApiResult<Json<Value>> {
    user.require(permissions::USER_READ)?;
    let include_email = user.can(permissions::USER_EMAIL_READ);
    let users = repo::list_users(&state.db, include_email).await?;
    Ok(Json(json!({ "users": users })))
}

/// 用户主页资料：昵称、注册时间、最近登录。需要登录，但只返回可公开字段。
pub async fn user_profile(
    State(state): State<AppState>,
    _user: AuthUser,
    Path(uid): Path<String>,
) -> ApiResult<Json<Value>> {
    let profile = repo::public_profile(&state.db, &uid)
        .await?
        .ok_or_else(|| crate::error::ApiError::not_found("用户不存在"))?;
    Ok(Json(json!({
        "id": profile.id,
        "display_name": profile.display_name,
        "created_at": profile.created_at,
        "last_login_at": profile.last_login_at,
        "followers_count": profile.followers_count,
        "following_count": profile.following_count,
    })))
}

pub async fn health() -> Json<Value> {
    Json(json!({ "status": "ok", "service": "lightstar-server" }))
}
