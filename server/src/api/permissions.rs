//! 权限管理接口。
//!
//! 路由统一挂在 `/api/permissions` 下：
//! - `GET    /api/permissions`            权限目录 + 角色清单
//! - `GET    /api/permissions/{uid}`      某人的角色、覆盖与最终有效权限
//! - `PUT    /api/permissions/{uid}`      整体设置角色与覆盖（原子）
//! - `DELETE /api/permissions/{uid}`      清空覆盖，保留角色
//!
//! 全部需要 `user:permission:update`；写入还要满足层级与防提权规则。

use std::collections::HashSet;

use axum::extract::{Path, State};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::auth::AuthUser;
use crate::error::{ApiError, ApiResult};
use crate::permissions::{self, Role};
use crate::repo;
use crate::state::AppState;

/// 目标用户的当前角色；未分配时等价于 `user`。
async fn target_role(state: &AppState, user_id: &str) -> ApiResult<Role> {
    Ok(repo::user_role(&state.db, user_id)
        .await?
        .as_deref()
        .map(Role::from_db)
        .unwrap_or(Role::User))
}

/// 读取：允许自己，或角色层级严格低于自己的用户。
fn ensure_can_view(actor: &AuthUser, target_id: &str, target: Role) -> ApiResult<()> {
    if actor.id == target_id {
        return Ok(());
    }
    if !permissions::is_strictly_lower(target, actor.role) {
        return Err(ApiError::forbidden("不能查看角色层级不低于自己的用户"));
    }
    Ok(())
}

/// 写入：禁止改自己，且目标层级必须严格低于自己。
///
/// 这条规则同时保证了 super 无法被降级：只有 rank 更高的角色才能改它，
/// 而系统里不存在比 super 更高的角色。
fn ensure_can_modify(actor: &AuthUser, target_id: &str, target: Role) -> ApiResult<()> {
    if actor.id == target_id {
        return Err(ApiError::bad_request("不能修改自己的权限"));
    }
    if !permissions::is_strictly_lower(target, actor.role) {
        return Err(ApiError::forbidden("不能修改角色层级不低于自己的用户"));
    }
    Ok(())
}

/// 组装某用户的完整授权视图。
async fn describe_user(state: &AppState, user_id: &str) -> ApiResult<Value> {
    let Some(snapshot) = repo::authorization_snapshot(&state.db, user_id).await? else {
        return Err(ApiError::not_found("用户不存在"));
    };
    let effective = permissions::effective_permissions(
        &snapshot.role_permissions,
        &snapshot.allows,
        &snapshot.denies,
    );
    let overrides = repo::user_overrides(&state.db, user_id).await?;
    Ok(json!({
        "user_id": user_id,
        "role": snapshot.role.as_str(),
        "overrides": overrides
            .iter()
            .map(|(permission, effect)| json!({ "permission": permission, "effect": effect }))
            .collect::<Vec<_>>(),
        "effective": effective,
    }))
}

/// 权限目录与角色清单。
pub async fn catalog(State(state): State<AppState>, user: AuthUser) -> ApiResult<Json<Value>> {
    user.require(permissions::USER_PERMISSION_UPDATE)?;

    let permissions = repo::permission_catalog(&state.db).await?;
    let roles = repo::role_catalog(&state.db).await?;

    Ok(Json(json!({
        "permissions": permissions
            .iter()
            .map(|(permission, description)| json!({
                "permission": permission,
                "description": description,
            }))
            .collect::<Vec<_>>(),
        "roles": roles
            .iter()
            .map(|(name, rank)| json!({ "name": name, "rank": rank }))
            .collect::<Vec<_>>(),
    })))
}

/// 某个用户的角色、覆盖与最终有效权限。
pub async fn get_user(
    State(state): State<AppState>,
    user: AuthUser,
    Path(uid): Path<String>,
) -> ApiResult<Json<Value>> {
    user.require(permissions::USER_PERMISSION_UPDATE)?;

    let target = repo::user_by_id(&state.db, &uid)
        .await?
        .ok_or_else(|| ApiError::not_found("用户不存在"))?;
    ensure_can_view(&user, &target.id, target_role(&state, &target.id).await?)?;

    let mut view = describe_user(&state, &target.id).await?;
    view["display_name"] = json!(target.display_name);
    Ok(Json(view))
}

#[derive(Deserialize)]
pub struct OverrideInput {
    pub permission: String,
    pub effect: String,
}

#[derive(Deserialize)]
pub struct UpdateAuthorizationRequest {
    pub role: String,
    #[serde(default)]
    pub overrides: Vec<OverrideInput>,
}

/// 整体设置某用户的角色与覆盖。
///
/// 角色与覆盖在同一个事务里替换：只写一半会让权限处于不可预期的中间态。
pub async fn put_user(
    State(state): State<AppState>,
    user: AuthUser,
    Path(uid): Path<String>,
    Json(req): Json<UpdateAuthorizationRequest>,
) -> ApiResult<Json<Value>> {
    user.require(permissions::USER_PERMISSION_UPDATE)?;

    let target = repo::user_by_id(&state.db, &uid)
        .await?
        .ok_or_else(|| ApiError::not_found("用户不存在"))?;
    let current_role = target_role(&state, &target.id).await?;
    ensure_can_modify(&user, &target.id, current_role)?;

    // 改角色与改覆盖是两种能力：只有实际改动角色时才要求 user:role:update，
    // 避免给"只能调个人权限"的管理员顺带授予了改角色的能力。
    if req.role != current_role.as_str() {
        user.require(permissions::USER_ROLE_UPDATE)?;
    }

    if !repo::role_exists(&state.db, &req.role).await? {
        return Err(ApiError::bad_request(format!("未知角色：{}", req.role)));
    }
    let new_role = Role::from_db(&req.role);
    // 只能授予严格低于自己的角色：否则 admin 可以量产同级 admin，
    // 或把自己的权限通过"另一个同位账户"绕回来。
    if new_role.rank() >= user.role.rank() {
        return Err(ApiError::forbidden(
            "不能把用户设置为与自己同级或更高的角色",
        ));
    }

    // 防锁死：把最后一个具备管理能力的账户降级会致使系统无人可管。
    if current_role.rank() >= Role::Admin.rank()
        && new_role.rank() < Role::Admin.rank()
        && repo::count_administrators(&state.db).await? <= 1
    {
        return Err(ApiError::bad_request("不能降级最后一个管理员"));
    }

    // 校验覆盖项：目录内存在、effect 合法、不重复、不越权授予。
    let mut seen: HashSet<&str> = HashSet::new();
    for item in &req.overrides {
        if !seen.insert(item.permission.as_str()) {
            return Err(ApiError::bad_request(format!(
                "同一权限不能重复设置：{}",
                item.permission
            )));
        }
        if item.effect != "allow" && item.effect != "deny" {
            return Err(ApiError::bad_request("effect 只能是 allow 或 deny"));
        }
        if !repo::permission_exists(&state.db, &item.permission).await? {
            return Err(ApiError::bad_request(format!(
                "未知权限：{}",
                item.permission
            )));
        }
        // 授出自己没有的权限，等于绕过层级限制自我提权。
        if item.effect == "allow" && !user.can(&item.permission) {
            return Err(ApiError::forbidden(format!(
                "不能授予自己没有的权限：{}",
                item.permission
            )));
        }
    }

    let before = describe_user(&state, &target.id).await?;
    let overrides: Vec<(String, String)> = req
        .overrides
        .iter()
        .map(|item| (item.permission.clone(), item.effect.clone()))
        .collect();

    repo::replace_user_authorization(&state.db, &target.id, &req.role, &overrides).await?;

    let after = describe_user(&state, &target.id).await?;
    if let Err(err) = repo::audit(
        &state.db,
        Some(&user.id),
        repo::AUDIT_AUTHORIZATION_UPDATED,
        Some(&target.id),
        json!({ "before": before, "after": after }),
    )
    .await
    {
        tracing::error!(error = %err.message, target = %target.id, "写入授权变更审计失败");
    }

    Ok(Json(after))
}

/// 清空某用户的个人覆盖，保留角色。
pub async fn delete_user_overrides(
    State(state): State<AppState>,
    user: AuthUser,
    Path(uid): Path<String>,
) -> ApiResult<Json<Value>> {
    user.require(permissions::USER_PERMISSION_UPDATE)?;

    let target = repo::user_by_id(&state.db, &uid)
        .await?
        .ok_or_else(|| ApiError::not_found("用户不存在"))?;
    ensure_can_modify(&user, &target.id, target_role(&state, &target.id).await?)?;

    let removed = repo::clear_user_overrides(&state.db, &target.id).await?;
    let after = describe_user(&state, &target.id).await?;
    if let Err(err) = repo::audit(
        &state.db,
        Some(&user.id),
        repo::AUDIT_AUTHORIZATION_OVERRIDES_CLEARED,
        Some(&target.id),
        json!({ "removed": removed, "after": after }),
    )
    .await
    {
        tracing::error!(error = %err.message, target = %target.id, "写入授权清理审计失败");
    }

    Ok(Json(after))
}
