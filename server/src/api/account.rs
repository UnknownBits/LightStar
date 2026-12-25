//! 密码账户、资料、会话设备管理。

use std::net::{IpAddr, SocketAddr};

use axum::extract::{ConnectInfo, Path, State};
use axum::http::HeaderMap;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use super::common::{build_session, normalize_email_shared, start_session};
use crate::auth::{self, clear_session_headers, AuthUser};
use crate::error::{ApiError, ApiResult};
use crate::login_limit;
use crate::models::{PasskeyView, SessionResponse};
use crate::repo;
use crate::state::AppState;
use rand::Rng;

fn normalize_email(raw: &str) -> ApiResult<String> {
    normalize_email_shared(raw)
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

/// 注册账户。注册本身不建立会话、不下发 Cookie：用户随后走登录流程，
/// `last_login_at` 也因此在首次真正登录时才会被写入。
///
/// 新账户默认状态为「未验证」，但登录与社区功能不受影响；状态仅供展示，
/// 由管理员在数据库中按需改为「启用」或「禁用」。
pub async fn register(
    State(state): State<AppState>,
    Json(req): Json<RegisterRequest>,
) -> ApiResult<Json<Value>> {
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

    // 注册即发验证邮件。邮件通道不可用时只记日志、不阻塞注册：
    // 账户本身已创建成功，用户可在登录后手动重新发送。
    let mut verification_sent = false;
    if let Some(mailer) = state.mailer.as_ref() {
        let code = format!("{:06}", rand::thread_rng().gen_range(0..1_000_000u32));
        match crate::api::email::issue_code(&state, mailer, &user, &code).await {
            Ok(_) => verification_sent = true,
            Err(err) => {
                tracing::warn!(%err.message, user = %user.id, "注册后发送验证邮件失败");
                let _ = mailer.dev_log_code(&user.email, &code, "注册");
            }
        }
    }

    Ok(Json(json!({
        "ok": true,
        "email": user.email,
        "verification_sent": verification_sent,
    })))
}

#[derive(Deserialize)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

/// 取客户端 IP：优先取 `X-Forwarded-For` 的最后一跳。
///
/// 生产部署只通过 Caddy 暴露应用端口，Caddy 会把真实来源追加到该头末尾；
/// 客户端自带的伪造值只会在更前面，因此取最后一跳。本地直连时退回 TCP 对端。
pub(super) fn client_ip(headers: &HeaderMap, peer: IpAddr) -> IpAddr {
    headers
        .get("x-forwarded-for")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.rsplit(',').next())
        .and_then(|value| value.trim().parse::<IpAddr>().ok())
        .unwrap_or(peer)
}

/// 账户与 IP 两个维度都记一次失败；任一维度触发锁定时留下告警日志。
async fn record_login_failure(state: &AppState, account_key: &str, ip_key: &str, ip: IpAddr) {
    let account_lock = state.login_limiter.record_failure(account_key).await;
    let ip_lock = state.login_limiter.record_failure(ip_key).await;
    if account_lock > 0 || ip_lock > 0 {
        tracing::warn!(
            ip = %ip,
            account_lock_secs = account_lock,
            ip_lock_secs = ip_lock,
            "登录失败次数过多，已临时锁定"
        );
    }
}

pub async fn login(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(req): Json<LoginRequest>,
) -> ApiResult<(HeaderMap, Json<SessionResponse>)> {
    let email = req.email.trim().to_lowercase();
    let ip = client_ip(&headers, peer.ip());
    let account_key = login_limit::account_key(&email);
    let ip_key = login_limit::ip_key(&ip.to_string());

    // 双维度任一处于锁定期就直接拒绝，不再校验密码。
    let locked = state
        .login_limiter
        .locked_for(&account_key)
        .await
        .max(state.login_limiter.locked_for(&ip_key).await);
    if let Some(retry_after) = locked {
        return Err(ApiError::too_many_requests_after(
            format!("尝试次数过多，请 {retry_after} 秒后再试"),
            retry_after,
        ));
    }

    let Some(user) = repo::user_by_email(&state.db, &email).await? else {
        record_login_failure(&state, &account_key, &ip_key, ip).await;
        return Err(ApiError::unauthorized("邮箱或密码不正确"));
    };

    let Some(hash) = user.password_hash.as_deref() else {
        record_login_failure(&state, &account_key, &ip_key, ip).await;
        return Err(ApiError::unauthorized(
            "该账户未设置密码，请使用通行密钥登录",
        ));
    };

    if !auth::verify_password(hash, &req.password) {
        record_login_failure(&state, &account_key, &ip_key, ip).await;
        return Err(ApiError::unauthorized("邮箱或密码不正确"));
    }

    // 凭据正确：清除账户维度的失败计数；IP 维度故意保留，
    // 防止攻击者用自己名下的正常账户登录一次就重置来源 IP 计数。
    state.login_limiter.clear(&account_key).await;

    // 密码正确后才提示禁用状态，避免把账户状态泄露给未通过身份验证的人。
    if let Err(err) = auth::ensure_account_enabled(user.account_status()) {
        if let Err(revoke_err) = state.sessions.revoke_user(&user.id).await {
            tracing::error!(%revoke_err.message, user = %user.id, "禁用账户登录时会话吊销失败");
        }
        return Err(err);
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

    let public = super::common::public_user(&state, &row).await?;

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

    // 先吊销会话（fail-closed），再清理数据；通行密钥与笔记会随用户级联删除。
    state.sessions.revoke_user(&user.id).await?;
    repo::delete_user(&state.db, &user.id).await?;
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

    let mut display_name: Option<String> = None;
    if let Some(name) = req.display_name {
        let name = name.trim();
        if name.is_empty() {
            return Err(ApiError::bad_request("昵称不能为空"));
        }
        display_name = Some(name.chars().take(32).collect());
    }

    let mut email_changed = false;
    let mut new_email: Option<String> = None;
    if let Some(email) = req.email {
        let email = normalize_email(&email)?;
        if email != target.email {
            if repo::user_by_email(&state.db, &email).await?.is_some() {
                return Err(ApiError::conflict("该邮箱已被注册"));
            }
            new_email = Some(email);
            email_changed = true;
        }
    }
    if display_name.is_none() && new_email.is_none() {
        return Err(ApiError::bad_request("没有需要更新的字段"));
    }

    if !repo::update_user(
        &state.db,
        &user.id,
        display_name.as_deref(),
        new_email.as_deref(),
    )
    .await?
    {
        return Err(ApiError::unauthorized("账户不存在"));
    }

    // 换邮箱后需要重新验证。禁用账户保持禁用；active/unverified 都回到 unverified。
    if email_changed {
        repo::mark_email_unverified(&state.db, &user.id, Some(&user.id)).await?;
        repo::invalidate_email_codes(&state.db, &user.id).await?;
        if let Err(err) = repo::audit(
            &state.db,
            Some(&user.id),
            repo::AUDIT_EMAIL_CHANGED,
            Some(&user.id),
            json!({ "from": target.email, "to": new_email.as_deref() }),
        )
        .await
        {
            tracing::error!(error = %err.message, user = %user.id, "写入邮箱变更审计失败");
        }
    }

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
    Ok((
        headers,
        Json(json!({ "ok": true, "user": super::common::public_user(&state, &fresh).await? })),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_ip_uses_last_forwarded_hop() {
        let mut headers = HeaderMap::new();
        headers.insert(
            "x-forwarded-for",
            "203.0.113.9, 198.51.100.7".parse().unwrap(),
        );
        let peer: IpAddr = "172.18.0.1".parse().unwrap();
        assert_eq!(
            client_ip(&headers, peer),
            "198.51.100.7".parse::<IpAddr>().unwrap()
        );
    }

    #[test]
    fn client_ip_falls_back_to_peer() {
        let peer: IpAddr = "127.0.0.1".parse().unwrap();
        assert_eq!(client_ip(&HeaderMap::new(), peer), peer);

        let mut headers = HeaderMap::new();
        headers.insert("x-forwarded-for", "not-an-ip".parse().unwrap());
        assert_eq!(client_ip(&headers, peer), peer);
    }
}
