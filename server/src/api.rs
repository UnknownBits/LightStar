use axum::extract::{Path, State};
use axum::http::header::USER_AGENT;
use axum::http::HeaderMap;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::auth::{self, clear_session_headers, AuthUser};
use crate::db::eq;
use crate::error::{ApiError, ApiResult};
use crate::flow::FlowState;
use crate::models::{PasskeyRow, PasskeyView, PublicUser, SessionResponse};
use crate::passkey::{self, StoredKey};
use crate::repo;
use crate::session;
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

async fn build_session(
    state: &AppState,
    user: crate::models::UserRow,
) -> ApiResult<SessionResponse> {
    let passkeys = repo::count_passkeys(&state.db, &user.id).await?;
    Ok(SessionResponse {
        user: PublicUser::from_row(&user, passkeys),
    })
}

/// 从 User-Agent 解析一个可读的设备描述（只保存解析结果，不保存原始 UA）。
fn device_label(headers: &HeaderMap) -> String {
    let ua = headers
        .get(USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();

    let os = if ua.contains("iPhone") {
        "iPhone"
    } else if ua.contains("iPad") {
        "iPad"
    } else if ua.contains("Android") {
        "Android"
    } else if ua.contains("Windows") {
        "Windows"
    } else if ua.contains("Mac OS X") || ua.contains("Macintosh") {
        "macOS"
    } else if ua.contains("Linux") {
        "Linux"
    } else {
        ""
    };

    // 顺序重要：Edge / Opera 的 UA 也包含 Chrome。
    let browser = if ua.contains("Edg/") {
        "Edge"
    } else if ua.contains("OPR/") || ua.contains("Opera") {
        "Opera"
    } else if ua.contains("Firefox/") {
        "Firefox"
    } else if ua.contains("Chrome/") || ua.contains("CriOS/") {
        "Chrome"
    } else if ua.contains("Safari/") {
        "Safari"
    } else {
        ""
    };

    match (browser.is_empty(), os.is_empty()) {
        (false, false) => format!("{browser} · {os}"),
        (false, true) => browser.to_string(),
        (true, false) => os.to_string(),
        (true, true) => "未知设备".to_string(),
    }
}

/// 为用户建立服务端会话，返回需要下发的 Set-Cookie 响应头。
async fn start_session(
    state: &AppState,
    user_id: &str,
    headers: &HeaderMap,
) -> ApiResult<HeaderMap> {
    let sid = session::new_session_id();
    let device = device_label(headers);
    state.sessions.create(&sid, user_id, &device).await?;
    Ok(auth::session_cookie(&sid, state.cookie_secure))
}

// ---------------------------------------------------------------- 密码账户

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

// ---------------------------------------------------------------- 通行密钥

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

    let public_key = serde_json::to_string(&verified.key)?;
    let row = repo::insert_passkey(
        &state.db,
        &verified.credential_id,
        &user.id,
        &label,
        &public_key,
        verified.sign_count as i64,
        transports_of(&req.credential).as_deref(),
    )
    .await?;

    tracing::info!(user = %user.id, aaguid = %verified.aaguid, alg = verified.key.alg, "已注册通行密钥");
    Ok(Json(PasskeyView::from(&row)))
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

    let stored: StoredKey = serde_json::from_str(&row.public_key)
        .map_err(|e| ApiError::internal(format!("凭证数据损坏：{e}")))?;

    let new_count = passkey::verify_assertion(
        &req.credential,
        &challenge,
        &state.allowed_origins,
        &state.rp_id,
        &stored,
        row.sign_count.max(0) as u32,
    )?;

    repo::update_passkey(&state.db, &row.id, &row.public_key, new_count as i64).await?;

    let user = repo::user_by_id(&state.db, &user_id)
        .await?
        .ok_or_else(|| ApiError::unauthorized("账户不存在"))?;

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
    if !rows.iter().any(|r| r.id == id) {
        return Err(ApiError::not_found("通行密钥不存在"));
    }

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
    Ok(Json(json!({ "ok": true })))
}

// ---------------------------------------------------------------- 数据

#[derive(Deserialize)]
pub struct CreateNoteRequest {
    pub title: String,
    #[serde(default)]
    pub content: String,
}

pub async fn list_notes(
    State(state): State<AppState>,
    user: AuthUser,
) -> ApiResult<Json<Vec<crate::models::NoteRow>>> {
    Ok(Json(repo::notes_for_user(&state.db, &user.id).await?))
}

pub async fn create_note(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<CreateNoteRequest>,
) -> ApiResult<Json<crate::models::NoteRow>> {
    let title = req.title.trim();
    if title.is_empty() {
        return Err(ApiError::bad_request("标题不能为空"));
    }
    if title.chars().count() > 120 {
        return Err(ApiError::bad_request("标题过长"));
    }
    let content = req.content.chars().take(20_000).collect::<String>();
    Ok(Json(
        repo::create_note(&state.db, &user.id, title, &content).await?,
    ))
}

#[derive(Deserialize)]
pub struct UpdateNoteRequest {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub content: Option<String>,
    #[serde(default)]
    pub pinned: Option<bool>,
}

pub async fn update_note(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i64>,
    Json(req): Json<UpdateNoteRequest>,
) -> ApiResult<Json<crate::models::NoteRow>> {
    let mut patch = serde_json::Map::new();
    if let Some(title) = req.title {
        let title = title.trim().to_string();
        if title.is_empty() {
            return Err(ApiError::bad_request("标题不能为空"));
        }
        patch.insert("title".into(), json!(title));
    }
    if let Some(content) = req.content {
        patch.insert(
            "content".into(),
            json!(content.chars().take(20_000).collect::<String>()),
        );
    }
    if let Some(pinned) = req.pinned {
        patch.insert("pinned".into(), json!(pinned));
    }
    if patch.is_empty() {
        return Err(ApiError::bad_request("没有需要更新的字段"));
    }
    patch.insert("updated_at".into(), json!(auth::now_iso()));

    repo::update_note(&state.db, &user.id, id, Value::Object(patch))
        .await?
        .map(Json)
        .ok_or_else(|| ApiError::not_found("笔记不存在"))
}

pub async fn delete_note(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i64>,
) -> ApiResult<Json<Value>> {
    if !repo::delete_note(&state.db, &user.id, id).await? {
        return Err(ApiError::not_found("笔记不存在"));
    }
    Ok(Json(json!({ "ok": true })))
}

pub async fn stats(State(state): State<AppState>, user: AuthUser) -> ApiResult<Json<Value>> {
    let passkeys = repo::count_passkeys(&state.db, &user.id).await?;
    let (notes, pinned) = repo::note_stats(&state.db, &user.id).await?;
    Ok(Json(json!({
        "notes": notes,
        "pinned": pinned,
        "passkeys": passkeys,
    })))
}

// ---------------------------------------------------------------- 用户列表（登录即可查看）

#[derive(Deserialize)]
pub struct UpdateUserRequest {
    pub display_name: Option<String>,
    pub email: Option<String>,
}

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
