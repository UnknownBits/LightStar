//! 通行密钥（WebAuthn）注册、登录与凭据管理。

use std::net::{IpAddr, SocketAddr};

use axum::extract::{ConnectInfo, Path, State};
use axum::http::HeaderMap;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use super::common::{build_session, start_session};
use crate::auth::AuthUser;
use crate::error::{ApiError, ApiResult};
use crate::flow::FlowState;
use crate::login_limit;
use crate::models::{PasskeyRow, PasskeyView, SessionResponse};
use crate::passkey::{self, PublicKey};
use crate::repo;
use crate::state::AppState;

fn transports_of(credential: &Value) -> Option<String> {
    let list = credential
        .get("response")?
        .get("transports")?
        .as_array()?
        .iter()
        .filter_map(|v| v.as_str())
        .collect::<Vec<_>>();
    if list.is_empty() {
        None
    } else {
        Some(list.join(","))
    }
}

fn allow_entry(row: &PasskeyRow) -> Value {
    let mut entry = json!({ "type": "public-key", "id": row.id });
    if let Some(t) = &row.transports {
        let list: Vec<&str> = t.split(',').filter(|s| !s.is_empty()).collect();
        if !list.is_empty() {
            entry["transports"] = json!(list);
        }
    }
    entry
}

pub async fn passkey_register_begin(
    State(state): State<AppState>,
    user: AuthUser,
) -> ApiResult<Json<Value>> {
    let rows = repo::passkeys_for_user(&state.db, &user.id).await?;
    let exclude = rows.iter().map(allow_entry).collect::<Vec<_>>();

    // AuthUser 只带用户 ID，这里按需取一次邮箱与昵称。
    let account = repo::user_by_id(&state.db, &user.id)
        .await?
        .ok_or_else(|| ApiError::unauthorized("账户不存在"))?;

    let challenge = passkey::new_challenge();
    let options = passkey::registration_options(
        &state.rp_name,
        &state.rp_id,
        &challenge,
        &passkey::user_handle(&user.id),
        &account.email,
        &account.display_name,
        exclude,
    );

    let flow_id = Uuid::new_v4().to_string();
    state
        .flows
        .put(
            flow_id.clone(),
            FlowState::Register {
                user_id: user.id.clone(),
                challenge,
            },
        )
        .await?;

    Ok(Json(json!({ "flow_id": flow_id, "public_key": options })))
}

pub async fn passkey_register_finish(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<FinishRequest>,
) -> ApiResult<Json<PasskeyView>> {
    let flow = state
        .flows
        .take(&req.flow_id)
        .await?
        .ok_or_else(|| ApiError::bad_request("注册流程已过期，请重新开始"))?;

    let (flow_user, challenge) = match flow {
        FlowState::Register { user_id, challenge } => (user_id, challenge),
        _ => return Err(ApiError::bad_request("注册流程状态不匹配")),
    };
    if flow_user != user.id {
        return Err(ApiError::unauthorized("流程与当前账户不匹配"));
    }

    let verified = passkey::verify_registration(
        &req.credential,
        &challenge,
        &state.allowed_origins,
        &state.rp_id,
    )?;

    let label = req
        .label
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(40).collect::<String>())
        .unwrap_or_else(|| "我的通行密钥".to_string());

    let public_key = verified.public_key;
    // 单条 INSERT ... ON CONFLICT DO NOTHING：并发注册同一凭证 ID 时只有一个成功，
    // 不会出现先查后插之间的覆盖窗口。
    let row = repo::insert_passkey(
        &state.db,
        repo::NewPasskey {
            id: &verified.credential_id,
            user_id: &user.id,
            label: &label,
            public_key: &public_key,
            alg: verified.alg as i16,
            sign_count: verified.sign_count as i64,
            transports: transports_of(&req.credential).as_deref(),
            aaguid: verified.aaguid.map(|uuid| uuid.to_string()),
            backup_eligible: verified.backup_eligible,
            backup_state: verified.backup_state,
        },
    )
    .await?
    .ok_or_else(|| ApiError::conflict("该通行密钥已经注册过了"))?;

    tracing::info!(
        user = %user.id,
        credential = %verified.credential_id,
        aaguid = ?verified.aaguid,
        alg = verified.alg,
        backup_eligible = verified.backup_eligible,
        backup_state = verified.backup_state,
        "已注册通行密钥"
    );
    audit_or_warn(
        &state,
        Some(&user.id),
        repo::AUDIT_PASSKEY_REGISTERED,
        Some(&verified.credential_id),
        json!({
            "label": &row.label,
            "alg": verified.alg,
            "aaguid": verified.aaguid.map(|uuid| uuid.to_string()),
            "backup_eligible": verified.backup_eligible,
            "backup_state": verified.backup_state,
            "transports": &row.transports,
        }),
    )
    .await;

    Ok(Json(PasskeyView::from(&row)))
}

/// 审计写入失败不影响主流程：业务已经成功，丢审计比丢用户操作更好。
/// 但必须留下错误日志，否则审计会被静默降级成「有时有、有时没有」。
async fn audit_or_warn(
    state: &AppState,
    actor_id: Option<&str>,
    event: &str,
    target_id: Option<&str>,
    detail: Value,
) {
    if let Err(err) = repo::audit(&state.db, actor_id, event, target_id, detail).await {
        tracing::error!(
            actor = ?actor_id,
            event = %event,
            target = ?target_id,
            error = %err.message,
            "写入审计日志失败"
        );
    }
}

#[derive(Deserialize)]
pub struct FinishRequest {
    pub flow_id: String,
    pub credential: Value,
    #[serde(default)]
    pub label: Option<String>,
}

/// 登录开始统一走发现式流程：不按邮箱查询用户，也不返回该账户的凭证列表，
/// 避免「邮箱/凭证是否存在」的响应差异形成账户枚举 Oracle。
pub async fn passkey_login_begin(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    let challenge = passkey::new_challenge();
    let flow = FlowState::DiscoverAuthenticate {
        challenge: challenge.clone(),
    };
    // allowCredentials 为空时，浏览器会展示当前站点所有可发现的通行密钥。
    let options = passkey::authentication_options(&state.rp_id, &challenge, vec![]);
    let flow_id = Uuid::new_v4().to_string();
    state.flows.put(flow_id.clone(), flow).await?;

    Ok(Json(json!({ "flow_id": flow_id, "public_key": options })))
}

fn rate_limited(retry_after: u64) -> ApiError {
    ApiError::too_many_requests_after(
        format!("尝试次数过多，请 {retry_after} 秒后再试"),
        retry_after,
    )
}

/// 通行密钥登录失败在账户与 IP 两个维度计数；任一维度触发锁定时留下告警日志。
async fn record_passkey_login_failure(
    state: &AppState,
    account_key: Option<&str>,
    ip_key: &str,
    ip: IpAddr,
) {
    let account_lock = match account_key {
        Some(key) => state.login_limiter.record_failure(key).await,
        None => 0,
    };
    let ip_lock = state.login_limiter.record_failure(ip_key).await;
    if account_lock > 0 || ip_lock > 0 {
        tracing::warn!(
            ip = %ip,
            account_lock_secs = account_lock,
            ip_lock_secs = ip_lock,
            "通行密钥登录失败次数过多，已临时锁定"
        );
    }
}

pub async fn passkey_login_finish(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(req): Json<FinishCredentialRequest>,
) -> ApiResult<(HeaderMap, Json<SessionResponse>)> {
    let ip = super::account::client_ip(&headers, peer.ip());
    let ip_key = login_limit::ip_key(&ip.to_string());
    if let Some(retry_after) = state.login_limiter.locked_for(&ip_key).await {
        return Err(rate_limited(retry_after));
    }

    let flow = state
        .flows
        .take(&req.flow_id)
        .await?
        .ok_or_else(|| ApiError::bad_request("登录流程已过期，请重新开始"))?;

    let challenge = match flow {
        FlowState::DiscoverAuthenticate { challenge } => challenge,
        FlowState::Register { .. } => return Err(ApiError::bad_request("登录流程状态不匹配")),
    };

    let credential_id = req
        .credential
        .get("id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| ApiError::bad_request("凭证缺少 id"))?
        .to_string();

    let row = match repo::passkey_by_id(&state.db, &credential_id).await? {
        Some(row) => row,
        None => {
            // 凭证不存在时无法得知所属账户，只记 IP 维度；仍消耗挑战并受限流保护。
            record_passkey_login_failure(&state, None, &ip_key, ip).await;
            return Err(ApiError::unauthorized("凭证不存在或不可用"));
        }
    };
    let user_id = row.user_id.clone();
    let account_key = login_limit::passkey_user_key(&user_id);

    // 查到凭证所属账户后、进入验签前检查账户锁定，避免锁定期间继续消耗验签 CPU。
    if let Some(retry_after) = state.login_limiter.locked_for(&account_key).await {
        return Err(rate_limited(retry_after));
    }

    let stored = PublicKey {
        cose: row.public_key.clone(),
        alg: row.alg as i64,
    };

    // 计数器超出 u32 只可能来自异常数据；饱和处理比截断取模更安全。
    let stored_count = u32::try_from(row.sign_count).unwrap_or(u32::MAX);

    let ctx = passkey::AssertionVerification {
        expected_challenge: &challenge,
        allowed_origins: &state.allowed_origins,
        rp_id: &state.rp_id,
        stored: &stored,
        stored_count,
        backup_eligible: row.backup_eligible,
        user_id: &user_id,
    };
    let outcome = match passkey::verify_assertion(&req.credential, &ctx) {
        Ok(outcome) => outcome,
        Err(err) => {
            record_passkey_login_failure(&state, Some(&account_key), &ip_key, ip).await;
            return Err(err);
        }
    };

    // 计数器异常先落审计，再按凭证类型决定是否阻断。
    // 同步型凭证的计数器不可靠，只记录风险；设备绑定凭证按克隆风险拒绝。
    if outcome.counter.is_regression() {
        let blocked = outcome.counter.blocks_login();
        tracing::warn!(
            user = %user_id,
            credential = %row.id,
            stored = outcome.counter.stored,
            presented = outcome.counter.presented,
            policy = outcome.counter.policy.as_str(),
            blocked,
            "通行密钥签名计数器未递增"
        );
        audit_or_warn(
            &state,
            Some(&user_id),
            repo::AUDIT_PASSKEY_COUNTER_REGRESSION,
            Some(&row.id),
            json!({
                "stored": outcome.counter.stored,
                "presented": outcome.counter.presented,
                "policy": outcome.counter.policy.as_str(),
                "backup_eligible": row.backup_eligible,
                "backup_state": outcome.backup_state,
                "aaguid": &row.aaguid,
                "blocked": blocked,
            }),
        )
        .await;

        if blocked {
            record_passkey_login_failure(&state, Some(&account_key), &ip_key, ip).await;
            return Err(ApiError::unauthorized("检测到计数器异常，可能是克隆的凭证"));
        }
    }

    // 验签与计数器检查通过后清除账户维度失败计数；IP 维度保留，防止跨账户撞库。
    state.login_limiter.clear(&account_key).await;

    let user = repo::user_by_id(&state.db, &user_id)
        .await?
        .ok_or_else(|| ApiError::unauthorized("账户不存在"))?;

    // 断言通过后再检查状态：禁用账户不应刷新计数器、最后登录时间或建立会话。
    if let Err(err) = crate::auth::ensure_account_enabled(user.account_status()) {
        if let Err(revoke_err) = state.sessions.revoke_user(&user.id).await {
            tracing::error!(%revoke_err.message, user = %user.id, "禁用账户登录时会话吊销失败");
        }
        return Err(err);
    }

    // 同步型凭证的备份状态可能在两次登录之间变化，登录时顺手刷新。
    repo::update_passkey(
        &state.db,
        &row.id,
        outcome.sign_count as i64,
        Some(outcome.backup_state),
    )
    .await?;

    repo::touch_login(&state.db, &user.id).await?;
    let headers = start_session(&state, &user.id, &headers).await?;
    let session = build_session(&state, user).await?;
    Ok((headers, Json(session)))
}

#[derive(Deserialize)]
pub struct FinishCredentialRequest {
    pub flow_id: String,
    pub credential: Value,
}

pub async fn list_passkeys(
    State(state): State<AppState>,
    user: AuthUser,
) -> ApiResult<Json<Vec<PasskeyView>>> {
    let rows = repo::passkeys_for_user(&state.db, &user.id).await?;
    Ok(Json(rows.iter().map(PasskeyView::from).collect()))
}

pub async fn delete_passkey(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let rows = repo::passkeys_for_user(&state.db, &user.id).await?;
    let target = rows
        .iter()
        .find(|r| r.id == id)
        .ok_or_else(|| ApiError::not_found("通行密钥不存在"))?;

    if rows.len() <= 1 {
        let has_password = repo::user_by_id(&state.db, &user.id)
            .await?
            .map(|u| u.password_hash.is_some())
            .unwrap_or(false);
        if !has_password {
            return Err(ApiError::bad_request(
                "这是账户唯一的登录方式，请先设置密码后再删除",
            ));
        }
    }

    if !repo::delete_passkey(&state.db, &id, &user.id).await? {
        return Err(ApiError::not_found("通行密钥不存在"));
    }

    audit_or_warn(
        &state,
        Some(&user.id),
        repo::AUDIT_PASSKEY_DELETED,
        Some(&id),
        json!({
            "label": &target.label,
            "aaguid": &target.aaguid,
            "backup_state": target.backup_state,
            // 删掉的是不是最后一枚可用凭证，便于事后判断风险
            "remaining": rows.len().saturating_sub(1),
        }),
    )
    .await;

    Ok(Json(json!({ "ok": true })))
}
