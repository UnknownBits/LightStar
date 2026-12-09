use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::auth::{self, clear_session_headers, session_headers, AuthUser};
use crate::db::{eq, json_patch};
use crate::error::{ApiError, ApiResult};
use crate::models::{PasskeyRow, PasskeyView, PublicUser, SessionResponse};
use crate::passkey::{self, StoredKey};
use crate::permissions;
use crate::repo;
use crate::state::{AppState, FlowState};

fn normalize_email(raw: &str) -> ApiResult<String> {
    let email = raw.trim().to_lowercase();
    let valid = email.len() >= 5
        && email.len() <= 254
        && email.contains('@')
        && email.split('@').nth(1).map(|d| d.contains('.')).unwrap_or(false);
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
    let role = permissions::Role::from_str(&user.role);
    let overrides = repo::permission_overrides(&state.db, &user.id).await?;
    let perms = permissions::effective_permissions(role, &overrides);
    let token = auth::issue_token(
        &state.jwt_secret,
        &user.id,
        &user.email,
        &user.display_name,
        role.as_str(),
        perms.clone(),
        user.token_version,
    )?;
    let mut public = PublicUser::from_row(&user, passkeys);
    public.permissions = perms;
    Ok(SessionResponse { token, user: public })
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

    let session = build_session(&state, user).await?;
    let headers = session_headers(&session.token, state.cookie_secure);
    Ok((headers, Json(session)))
}

#[derive(Deserialize)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

pub async fn login(
    State(state): State<AppState>,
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
    let session = build_session(&state, user).await?;
    let headers = session_headers(&session.token, state.cookie_secure);
    Ok((headers, Json(session)))
}

pub async fn logout() -> (HeaderMap, Json<Value>) {
    (clear_session_headers(), Json(json!({ "ok": true })))
}

pub async fn me(State(state): State<AppState>, user: AuthUser) -> ApiResult<Json<Value>> {
    let row = repo::user_by_id(&state.db, &user.id)
        .await?
        .ok_or_else(|| ApiError::unauthorized("账户不存在"))?;
    let passkeys = repo::passkeys_for_user(&state.db, &user.id).await?;
    let (note_count, pinned) = repo::note_stats(&state.db, &user.id).await?;
    let overrides = repo::permission_overrides(&state.db, &user.id).await?;
    let perms = permissions::effective_permissions(user.role, &overrides);

    let mut public = PublicUser::from_row(&row, passkeys.len());
    public.permissions = perms;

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

/// 用户删除自己的账户及全部关联数据。需要密码验证。
#[derive(Deserialize)]
pub struct DeleteMeRequest {
    pub password: String,
}

pub async fn delete_me(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<DeleteMeRequest>,
) -> ApiResult<Json<Value>> {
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

    state.db.delete("user_passkeys", vec![("user_id".into(), eq(&user.id))]).await?;
    state.db.delete("user_permissions", vec![("user_id".into(), eq(&user.id))]).await?;
    state.db.delete("user_notes", vec![("owner_id".into(), eq(&user.id))]).await?;
    state.db.delete("app_users", vec![("id".into(), eq(&user.id))]).await?;
    Ok(Json(json!({ "ok": true })))
}

/// 用户修改自己的资料（昵称 / 邮箱）。改邮箱会提升 token_version 使旧令牌失效。
pub async fn update_me(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<UpdateUserRequest>,
) -> ApiResult<Json<Value>> {
    let target = repo::user_by_id(&state.db, &user.id)
        .await?
        .ok_or_else(|| ApiError::unauthorized("账户不存在"))?;

    let mut patch = serde_json::Map::new();
    if let Some(name) = req.display_name {
        let name = name.trim();
        if name.is_empty() {
            return Err(ApiError::bad_request("昵称不能为空"));
        }
        patch.insert("display_name".into(), json!(name.chars().take(32).collect::<String>()));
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

    // 只有邮箱变更才提升版本（旧 token 的 email claim 不能继续用作身份标识）。
    // 昵称变更不需要踢下线：直接签发含新昵称的 token 给前端替换即可。
    if email_changed {
        repo::bump_token_version(&state.db, &user.id).await?;
    }
    let fresh = repo::user_by_id(&state.db, &user.id)
        .await?
        .ok_or_else(|| ApiError::internal("读取更新后的用户失败"))?;
    let session = build_session(&state, fresh).await?;
    Ok(Json(json!({ "ok": true, "token": session.token, "user": session.user })))
}

// ---------------------------------------------------------------- 通行密钥

pub async fn passkey_register_begin(
    State(state): State<AppState>,
    user: AuthUser,
) -> ApiResult<Json<Value>> {
    let rows = repo::passkeys_for_user(&state.db, &user.id).await?;
    let exclude = rows.iter().map(allow_entry).collect::<Vec<_>>();

    let challenge = passkey::new_challenge();
    let options = passkey::registration_options(
        &state.rp_name,
        &state.rp_id,
        &challenge,
        &user_handle(&user.id),
        &user.email,
        &user.name,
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
        .await;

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
        .await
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
    state.flows.put(flow_id.clone(), flow).await;

    Ok(Json(json!({ "flow_id": flow_id, "public_key": options })))
}

pub async fn passkey_login_finish(
    State(state): State<AppState>,
    Json(req): Json<FinishCredentialRequest>,
) -> ApiResult<(HeaderMap, Json<SessionResponse>)> {
    let flow = state
        .flows
        .take(&req.flow_id)
        .await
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
        .filter(|r| bound_user.as_deref().map(|u| u == r.user_id).unwrap_or(true))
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
    let session = build_session(&state, user).await?;
    let headers = session_headers(&session.token, state.cookie_secure);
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

// ---------------------------------------------------------------- 管理接口（按权限保护）

/// 列出所有用户（需 admin:panel 权限）。
pub async fn admin_users(
    State(state): State<AppState>,
    user: AuthUser,
) -> ApiResult<Json<Value>> {
    if !user.can(permissions::PERMISSION_ADMIN_PANEL) {
        return Err(ApiError::unauthorized("需要管理员权限"));
    }
    let rows: Vec<Value> = state
        .db
        .select(
            "app_users",
            vec![("select".into(), "id,email,display_name,role,created_at,last_login_at".into())],
        )
        .await?;
    Ok(Json(json!({ "users": rows })))
}

#[derive(Deserialize)]
pub struct SetRoleRequest {
    pub user_id: String,
    pub role: String,
}

/// 设置用户角色（需 user:set_role 权限）。改完提升 token_version 使旧令牌立即失效。
pub async fn admin_set_role(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<SetRoleRequest>,
) -> ApiResult<Json<Value>> {
    if !user.can(permissions::PERMISSION_USER_SET_ROLE) {
        return Err(ApiError::unauthorized("需要管理员权限"));
    }
    let role = match req.role.as_str() {
        "user" | "moderator" | "admin" => req.role.as_str(),
        _ => return Err(ApiError::bad_request("角色必须是 user / moderator / admin")),
    };
    let target = repo::user_by_id(&state.db, &req.user_id)
        .await?
        .ok_or_else(|| ApiError::not_found("用户不存在"))?;
    state
        .db
        .update::<Value>(
            "app_users",
            vec![("id".into(), eq(&req.user_id))],
            json_patch(vec![("role".into(), json!(role))]),
        )
        .await?;
    // 若目标就是操作者本人，令牌里的旧角色需要立即失效。
    if target.id == user.id {
        repo::bump_token_version(&state.db, &target.id).await?;
    }
    Ok(Json(json!({ "ok": true, "role": role })))
}

/// 删除用户及其全部关联数据（需 user:ban 权限，不能删除自己）。
pub async fn admin_delete_user(
    State(state): State<AppState>,
    user: AuthUser,
    Path(user_id): Path<String>,
) -> ApiResult<Json<Value>> {
    if !user.can(permissions::PERMISSION_USER_BAN) {
        return Err(ApiError::unauthorized("需要管理员权限"));
    }
    if user_id == user.id {
        return Err(ApiError::bad_request("不能删除当前登录的账户"));
    }
    let target = repo::user_by_id(&state.db, &user_id)
        .await?
        .ok_or_else(|| ApiError::not_found("用户不存在"))?;

    // 级联清理关联数据：通行密钥、权限覆盖、笔记。
    state.db.delete("user_passkeys", vec![("user_id".into(), eq(&user_id))]).await?;
    state.db.delete("user_permissions", vec![("user_id".into(), eq(&user_id))]).await?;
    state.db.delete("user_notes", vec![("owner_id".into(), eq(&user_id))]).await?;
    state.db.delete("app_users", vec![("id".into(), eq(&user_id))]).await?;

    tracing::info!(user = %target.email, by = %user.id, "管理员删除了账户");
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
pub struct UpdateUserRequest {
    pub display_name: Option<String>,
    pub email: Option<String>,
}

/// 修改用户资料（昵称 / 邮箱），需 user:set_role 权限。
pub async fn admin_update_user(
    State(state): State<AppState>,
    user: AuthUser,
    Path(user_id): Path<String>,
    Json(req): Json<UpdateUserRequest>,
) -> ApiResult<Json<Value>> {
    if !user.can(permissions::PERMISSION_USER_SET_ROLE) {
        return Err(ApiError::unauthorized("需要管理员权限"));
    }
    let target = repo::user_by_id(&state.db, &user_id)
        .await?
        .ok_or_else(|| ApiError::not_found("用户不存在"))?;

    let mut patch = serde_json::Map::new();

    if let Some(name) = req.display_name {
        let name = name.trim();
        if name.is_empty() {
            return Err(ApiError::bad_request("昵称不能为空"));
        }
        patch.insert("display_name".into(), json!(name.chars().take(32).collect::<String>()));
    }

    if let Some(email) = req.email {
        let email = normalize_email(&email)?;
        if email != target.email {
            if repo::user_by_email(&state.db, &email).await?.is_some() {
                return Err(ApiError::conflict("该邮箱已被注册"));
            }
            patch.insert("email".into(), json!(email));
        }
    }

    if patch.is_empty() {
        return Err(ApiError::bad_request("没有需要更新的字段"));
    }

    let updated: Vec<Value> = state
        .db
        .update(
            "app_users",
            vec![("id".into(), eq(&user_id))],
            Value::Object(patch),
        )
        .await?;
    // JWT 里带了 email/name，目标不是自己时提升版本让新资料立即生效。
    if user_id != user.id {
        repo::bump_token_version(&state.db, &user_id).await?;
    }
    Ok(Json(json!({ "ok": true, "user": updated.into_iter().next() })))
}

/// 列出指定用户的个人权限覆盖（需 admin:panel）。
pub async fn admin_user_permissions(
    State(state): State<AppState>,
    user: AuthUser,
    Path(user_id): Path<String>,
) -> ApiResult<Json<Value>> {
    if !user.can(permissions::PERMISSION_ADMIN_PANEL) {
        return Err(ApiError::unauthorized("需要管理员权限"));
    }
    let rows = repo::permission_overrides(&state.db, &user_id).await?;
    let values: Vec<Value> = rows
        .iter()
        .map(|o| {
            json!({
                "permission": o.permission,
                "effect": match o.effect {
                    permissions::OverrideEffect::Allow => "allow",
                    permissions::OverrideEffect::Deny => "deny",
                },
            })
        })
        .collect();
    Ok(Json(json!({ "permissions": values })))
}

#[derive(Deserialize)]
pub struct SetPermissionRequest {
    pub permission: String,
    pub effect: String,
}

/// 设置个人权限覆盖（需 user:set_role）。变更目标后提升其 token_version 使权限立即生效。
pub async fn admin_set_permission(
    State(state): State<AppState>,
    user: AuthUser,
    Path(user_id): Path<String>,
    Json(req): Json<SetPermissionRequest>,
) -> ApiResult<Json<Value>> {
    if !user.can(permissions::PERMISSION_USER_SET_ROLE) {
        return Err(ApiError::unauthorized("需要管理员权限"));
    }
    if req.permission.len() > 100 || req.permission.is_empty() {
        return Err(ApiError::bad_request("权限标识不合法"));
    }
    let effect = match req.effect.as_str() {
        "allow" | "deny" => req.effect.as_str(),
        _ => return Err(ApiError::bad_request("effect 必须是 allow 或 deny")),
    };
    // 主键是 (user_id, permission)，先删再插实现 upsert。
    state
        .db
        .delete(
            "user_permissions",
            vec![("user_id".into(), eq(&user_id)), ("permission".into(), eq(&req.permission))],
        )
        .await?;
    state
        .db
        .insert::<Value>(
            "user_permissions",
            json!([{
                "user_id": user_id,
                "permission": req.permission,
                "effect": effect,
            }]),
        )
        .await?;
    // 目标不是操作者本人时，提升其 token_version 让新权限立即生效。
    // 改自己时不能提升，否则会把自己的会话踢下线；前端会主动 loadMe() 刷新。
    if user_id != user.id {
        repo::bump_token_version(&state.db, &user_id).await?;
    }
    Ok(Json(json!({ "ok": true })))
}

/// 删除个人权限覆盖（需 user:set_role）。
pub async fn admin_delete_permission(
    State(state): State<AppState>,
    user: AuthUser,
    Path((user_id, permission)): Path<(String, String)>,
) -> ApiResult<Json<Value>> {
    if !user.can(permissions::PERMISSION_USER_SET_ROLE) {
        return Err(ApiError::unauthorized("需要管理员权限"));
    }
    state
        .db
        .delete(
            "user_permissions",
            vec![("user_id".into(), eq(&user_id)), ("permission".into(), eq(&permission))],
        )
        .await?;
    if user_id != user.id {
        repo::bump_token_version(&state.db, &user_id).await?;
    }
    Ok(Json(json!({ "ok": true })))
}

pub async fn health() -> Json<Value> {
    Json(json!({ "status": "ok", "service": "lightstar-server" }))
}
