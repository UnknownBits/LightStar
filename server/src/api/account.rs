//! 密码账户、资料、会话设备管理。

use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use super::common::{build_session, start_session};
use crate::auth::{self, clear_session_headers, AuthUser};
use crate::db::eq;
use crate::error::{ApiError, ApiResult};
use crate::models::{PasskeyView, PublicUser, SessionResponse};
use crate::repo;
use crate::state::AppState;

fn normalize_email(raw: &str) -> ApiResult<String> {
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

fn validate_password(password: &str) -> ApiResult<()> {
    if password.chars().count() < 8 {
        return Err(ApiError::bad_request("密码至少需要 8 位字符"));
    }
    Ok(())
}

#[derive(Deserialize)]
pub struct RegisterRequest {
    pub email: String,
    pub password: String,
    pub display_name: Option<String>,
}

pub async fn register(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<RegisterRequest>,
) -> ApiResult<(HeaderMap, Json<SessionResponse>)> {
    let email = normalize_email(&req.email)?;
    validate_password(&req.password)?;

    let display_name = req
        .display_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(32).collect::<String>())
        .unwrap_or_else(|| email.split('@').next().unwrap_or("用户").to_string());

    if repo::user_by_email(&state.db, &email).await?.is_some() {
        return Err(ApiError::conflict("该邮箱已被注册"));
    }

    let hash = auth::hash_password(&req.password)?;
    let user = match repo::create_user(&state.db, &email, &display_name, Some(&hash)).await {
        Ok(u) => u,
        Err(e) if e.status == axum::http::StatusCode::CONFLICT => {
            return Err(ApiError::conflict("该邮箱已被注册"))
        }
        Err(e) => return Err(e),
    };

    let headers = start_session(&state, &user.id, &headers).await?;
    let session = build_session(&state, user).await?;
    Ok((headers, Json(session)))
}

#[derive(Deserialize)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

pub async fn login(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<LoginRequest>,
) -> ApiResult<(HeaderMap, Json<SessionResponse>)> {
    let email = req.email.trim().to_lowercase();
    let user = repo::user_by_email(&state.db, &email)
        .await?
        .ok_or_else(|| ApiError::unauthorized("邮箱或密码不正确"))?;

    let hash = user
        .password_hash
        .as_deref()
        .ok_or_else(|| ApiError::unauthorized("该账户未设置密码，请使用通行密钥登录"))?;

    if !auth::verify_password(hash, &req.password) {
        return Err(ApiError::unauthorized("邮箱或密码不正确"));
    }

    repo::touch_login(&state.db, &user.id).await?;
    let headers = start_session(&state, &user.id, &headers).await?;
    let session = build_session(&state, user).await?;
    Ok((headers, Json(session)))
}

pub async fn logout(State(state): State<AppState>, headers: HeaderMap) -> (HeaderMap, Json<Value>) {
    // 服务端删除会话记录 → 该 Cookie 立刻作废，不存在「token 还没过期」的窗口。
    if let Some(sid) = auth::cookie_value(&headers, auth::SESSION_COOKIE) {
        if let Err(err) = state.sessions.revoke(&sid).await {
            // 存储故障也必须清 Cookie；这里记录错误，不阻塞用户登出。
            tracing::error!(%err.message, "登出时会话吊销失败");
        }
    }
    (clear_session_headers(), Json(json!({ "ok": true })))
}

pub async fn me(State(state): State<AppState>, user: AuthUser) -> ApiResult<Json<Value>> {
    let row = repo::user_by_id(&state.db, &user.id)
        .await?
        .ok_or_else(|| ApiError::unauthorized("账户不存在"))?;
    let passkeys = repo::passkeys_for_user(&state.db, &user.id).await?;
    let (note_count, pinned) = repo::note_stats(&state.db, &user.id).await?;

    let public = PublicUser::from_row(&row, passkeys.len());

    Ok(Json(json!({
        "user": public,
        "passkeys": passkeys.iter().map(PasskeyView::from).collect::<Vec<_>>(),
        "stats": {
            "notes": note_count,
            "pinned": pinned,
            "passkeys": passkeys.len(),
        }
    })))
}

/// 当前账户的所有登录设备（有效会话）。
pub async fn list_sessions(
    State(state): State<AppState>,
    user: AuthUser,
) -> ApiResult<Json<Value>> {
    let sessions = state.sessions.list_for_user(&user.id).await?;
    let list: Vec<Value> = sessions
        .into_iter()
        .map(|s| {
            json!({
                "id": s.id,
                "device": s.device,
                "created_at": s.created_at,
                "last_seen": s.last_seen,
                "current": s.id == user.session_id,
            })
        })
        .collect();
    Ok(Json(json!({ "sessions": list })))
}

/// 退出指定设备（吊销该会话）。当前设备请走 /auth/logout。
pub async fn revoke_session(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    if id == user.session_id {
        return Err(ApiError::bad_request("不能退出当前设备，请使用退出登录"));
    }
    if !state.sessions.revoke_owned(&id, &user.id).await? {
        return Err(ApiError::not_found("设备不存在或已退出"));
    }
    Ok(Json(json!({ "ok": true })))
}

/// 用户删除自己的账户及全部关联数据。需要密码验证。
#[derive(Deserialize)]
pub struct DeleteMeRequest {
    pub password: String,
}

pub async fn delete_me(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<DeleteMeRequest>,
) -> ApiResult<(HeaderMap, Json<Value>)> {
    let target = repo::user_by_id(&state.db, &user.id)
        .await?
        .ok_or_else(|| ApiError::unauthorized("账户不存在"))?;
    let hash = target
        .password_hash
        .as_deref()
        .ok_or_else(|| ApiError::bad_request("该账户未设置密码，无法验证删除"))?;
    if !auth::verify_password(hash, &req.password) {
        return Err(ApiError::unauthorized("密码不正确"));
    }

    // 先吊销会话（fail-closed），再清理数据。
    state.sessions.revoke_user(&user.id).await?;
    state
        .db
        .delete("user_passkeys", vec![("user_id".into(), eq(&user.id))])
        .await?;
    state
        .db
        .delete("user_notes", vec![("owner_id".into(), eq(&user.id))])
        .await?;
    state
        .db
        .delete("app_users", vec![("id".into(), eq(&user.id))])
        .await?;
    Ok((clear_session_headers(), Json(json!({ "ok": true }))))
}

#[derive(Deserialize)]
pub struct UpdateUserRequest {
    pub display_name: Option<String>,
    pub email: Option<String>,
}

/// 用户修改自己的资料（昵称 / 邮箱）。
pub async fn update_me(
    State(state): State<AppState>,
    user: AuthUser,
    headers: HeaderMap,
    Json(req): Json<UpdateUserRequest>,
) -> ApiResult<(HeaderMap, Json<Value>)> {
    let target = repo::user_by_id(&state.db, &user.id)
        .await?
        .ok_or_else(|| ApiError::unauthorized("账户不存在"))?;

    let mut patch = serde_json::Map::new();
    if let Some(name) = req.display_name {
        let name = name.trim();
        if name.is_empty() {
            return Err(ApiError::bad_request("昵称不能为空"));
        }
        patch.insert(
            "display_name".into(),
            json!(name.chars().take(32).collect::<String>()),
        );
    }
    let mut email_changed = false;
    if let Some(email) = req.email {
        let email = normalize_email(&email)?;
        if email != target.email {
            if repo::user_by_email(&state.db, &email).await?.is_some() {
                return Err(ApiError::conflict("该邮箱已被注册"));
            }
            patch.insert("email".into(), json!(email));
            email_changed = true;
        }
    }
    if patch.is_empty() {
        return Err(ApiError::bad_request("没有需要更新的字段"));
    }

    state
        .db
        .update::<Value>(
            "app_users",
            vec![("id".into(), eq(&user.id))],
            Value::Object(patch),
        )
        .await?;

    // 邮箱是身份标识的一部分：变更后作废该用户的全部旧会话，只保留当前这一枚。
    let headers = if email_changed {
        state.sessions.revoke_user(&user.id).await?;
        start_session(&state, &user.id, &headers).await?
    } else {
        HeaderMap::new()
    };

    let fresh = repo::user_by_id(&state.db, &user.id)
        .await?
        .ok_or_else(|| ApiError::internal("读取更新后的用户失败"))?;
    let passkeys = repo::count_passkeys(&state.db, &user.id).await?;
    Ok((
        headers,
        Json(json!({ "ok": true, "user": PublicUser::from_row(&fresh, passkeys) })),
    ))
}
