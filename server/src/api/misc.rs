//! 健康检查与用户列表。

use axum::extract::State;
use axum::Json;
use serde_json::{json, Value};

use crate::auth::AuthUser;
use crate::error::ApiResult;
use crate::repo;
use crate::state::AppState;

/// 列出所有用户（只读，任何已登录用户可访问）。
pub async fn list_users(State(state): State<AppState>, _user: AuthUser) -> ApiResult<Json<Value>> {
    let users = repo::list_users(&state.db).await?;
    Ok(Json(json!({ "users": users })))
}

pub async fn health() -> Json<Value> {
    Json(json!({ "status": "ok", "service": "lightstar-server" }))
}
