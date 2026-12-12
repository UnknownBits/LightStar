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
    let rows: Vec<Value> = state
        .db
        .select(
            "app_users",
            vec![(
                "select".into(),
                "id,email,display_name,created_at,last_login_at,password_hash".into(),
            )],
        )
        .await?;
    // 给每个用户附带真实的通行密钥数量，用于统计「通行密钥账户」。
    let mut users = Vec::with_capacity(rows.len());
    for mut row in rows {
        let id = row
            .get("id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let count = repo::count_passkeys(&state.db, &id).await?;
        row["passkey_count"] = json!(count);
        row["has_password"] = json!(row.get("password_hash").and_then(|v| v.as_str()).is_some());
        row.as_object_mut().map(|m| m.remove("password_hash")); // 绝不外泄密码哈希
        users.push(row);
    }
    Ok(Json(json!({ "users": users })))
}

pub async fn health() -> Json<Value> {
    Json(json!({ "status": "ok", "service": "lightstar-server" }))
}
