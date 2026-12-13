//! 通行密钥（WebAuthn）注册、登录与凭据管理。

use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::common::{build_session, start_session};
use crate::auth::AuthUser;
use crate::error::{ApiError, ApiResult};
use crate::flow::FlowState;
use crate::models::{PasskeyRow, PasskeyView, SessionResponse};
use crate::passkey::{self, PublicKey};
use crate::repo;
use crate::state::AppState;

/// WebAuthn 的 user handle：由用户 ID 派生的稳定、不可逆的 16 字节标识。
fn user_handle(user_id: &str) -> String {
    let digest = Sha256::digest(user_id.as_bytes());
    passkey::b64url(&digest[..16])
}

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
        &user_handle(&user.id),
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

    if let Some(existing) = repo::passkey_by_id(&state.db, &verified.credential_id).await? {
        if existing.user_id != user.id {
            return Err(ApiError::conflict("该通行密钥已绑定到其他账户"));
        }
        return Err(ApiError::conflict("该通行密钥已经注册过了"));
    }

    let label = req
        .label
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(40).collect::<String>())
        .unwrap_or_else(|| "我的通行密钥".to_string());

    let public_key = verified.public_key;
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
    .await?;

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

#[derive(Deserialize)]
pub struct PasskeyLoginBeginRequest {
    /// 可选：传入邮箱时只展示该用户的通行密钥；不传则使用发现式凭据。
    #[serde(default)]
    pub email: Option<String>,
}

pub async fn passkey_login_begin(
    State(state): State<AppState>,
    Json(req): Json<PasskeyLoginBeginRequest>,
) -> ApiResult<Json<Value>> {
    let challenge = passkey::new_challenge();
    let email = req
        .email
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());

    let (flow, allow) = if let Some(email) = email {
        let email = email.to_lowercase();
        let user = repo::user_by_email(&state.db, &email)
            .await?
            .ok_or_else(|| ApiError::unauthorized("该邮箱没有可用的通行密钥"))?;
        let rows = repo::passkeys_for_user(&state.db, &user.id).await?;
        if rows.is_empty() {
            return Err(ApiError::unauthorized("该邮箱没有可用的通行密钥"));
        }
        let allow = rows.iter().map(allow_entry).collect::<Vec<_>>();
        (
            FlowState::Authenticate {
                user_id: user.id,
                challenge: challenge.clone(),
            },
            allow,
        )
    } else {
        // allowCredentials 为空时，浏览器会展示当前站点所有可发现的通行密钥。
        (
            FlowState::DiscoverAuthenticate {
                challenge: challenge.clone(),
            },
            vec![],
        )
    };

    let options = passkey::authentication_options(&state.rp_id, &challenge, allow);
    let flow_id = Uuid::new_v4().to_string();
    state.flows.put(flow_id.clone(), flow).await?;

    Ok(Json(json!({ "flow_id": flow_id, "public_key": options })))
}

pub async fn passkey_login_finish(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<FinishCredentialRequest>,
) -> ApiResult<(HeaderMap, Json<SessionResponse>)> {
    let flow = state
        .flows
        .take(&req.flow_id)
        .await?
        .ok_or_else(|| ApiError::bad_request("登录流程已过期，请重新开始"))?;

    let (bound_user, challenge) = match flow {
        FlowState::Authenticate { user_id, challenge } => (Some(user_id), challenge),
        FlowState::DiscoverAuthenticate { challenge } => (None, challenge),
        FlowState::Register { .. } => return Err(ApiError::bad_request("登录流程状态不匹配")),
    };

    let credential_id = req
        .credential
        .get("id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| ApiError::bad_request("凭证缺少 id"))?
        .to_string();

    let row = repo::passkey_by_id(&state.db, &credential_id)
        .await?
        .filter(|r| {
            bound_user
                .as_deref()
                .map(|u| u == r.user_id)
                .unwrap_or(true)
        })
        .ok_or_else(|| ApiError::unauthorized("凭证不存在或不属于该账户"))?;
    let user_id = row.user_id.clone();

    let stored = PublicKey {
        cose: row.public_key.clone(),
        alg: row.alg as i64,
    };

    // 计数器超出 u32 只可能来自异常数据；饱和处理比截断取模更安全。
    let stored_count = u32::try_from(row.sign_count).unwrap_or(u32::MAX);

    let outcome = passkey::verify_assertion(
        &req.credential,
        &challenge,
        &state.allowed_origins,
        &state.rp_id,
        &stored,
        stored_count,
        row.backup_eligible,
    )?;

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
            return Err(ApiError::unauthorized("检测到计数器异常，可能是克隆的凭证"));
        }
    }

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
