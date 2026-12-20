//! 帖子板块接口。
//!
//! - `GET    /api/post-categories`        公开：启用板块 + 当前用户能否发帖
//! - `GET    /api/admin/post-categories`  管理端：含停用板块
//! - `POST   /api/admin/post-categories`  创建板块
//! - `PATCH  /api/admin/post-categories/{id}` 修改板块（slug 不可改）

use axum::extract::{Path, State};
use axum::Json;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{json, Value};

use super::common::{audit_best_effort, parse_uuid_field};
use crate::auth::{AuthUser, OptionalAuthUser};
use crate::content;
use crate::error::{ApiError, ApiResult};
use crate::permissions;
use crate::repo::{self, CategoryPatch, CategoryRow, NewCategory};
use crate::state::AppState;

#[derive(Debug, Serialize)]
pub struct CategoryView {
    pub id: String,
    pub slug: String,
    pub name: String,
    pub description: String,
    pub icon: String,
    pub required_permission: Option<String>,
    pub sort_order: i32,
    pub is_active: bool,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    /// 当前请求者能否在此板块发帖（游客恒为 false）。
    pub can_post: bool,
}

impl CategoryView {
    fn from_row(row: CategoryRow, viewer: Option<&AuthUser>) -> Self {
        let can_post = row.is_active
            && viewer.is_some_and(|user| {
                user.can(permissions::POST_CREATE)
                    && row
                        .required_permission
                        .as_deref()
                        .is_none_or(|required| user.can(required))
            });
        let CategoryRow {
            id,
            slug,
            name,
            description,
            icon,
            required_permission,
            sort_order,
            is_active,
            created_at,
            updated_at,
        } = row;
        Self {
            id,
            slug,
            name,
            description,
            icon,
            required_permission,
            sort_order,
            is_active,
            created_at,
            updated_at,
            can_post,
        }
    }
}

fn validate_slug(raw: &str) -> ApiResult<String> {
    let slug = raw.trim();
    let starts_ok = slug
        .as_bytes()
        .first()
        .is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit());
    let valid = !slug.is_empty()
        && slug.len() <= 32
        && starts_ok
        && slug
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    if !valid {
        return Err(ApiError::bad_request(
            "slug 只能由小写字母、数字和连字符组成，以字母或数字开头，最长 32 个字符",
        ));
    }
    Ok(slug.to_string())
}

/// 校验并规范化 `required_permission`：空白视为无额外权限要求，非空必须存在于权限目录。
async fn validate_required_permission(
    state: &AppState,
    raw: Option<&str>,
) -> ApiResult<Option<String>> {
    let Some(value) = raw else {
        return Ok(None);
    };
    let value = value.trim();
    if value.is_empty() {
        return Ok(None);
    }
    if !repo::permission_exists(&state.db, value).await? {
        return Err(ApiError::bad_request(format!("未知权限：{value}")));
    }
    Ok(Some(value.to_string()))
}

pub async fn list_public(
    State(state): State<AppState>,
    viewer: OptionalAuthUser,
) -> ApiResult<Json<Value>> {
    let rows = repo::list_categories(&state.db, false).await?;
    let categories: Vec<CategoryView> = rows
        .into_iter()
        .map(|row| CategoryView::from_row(row, viewer.0.as_ref()))
        .collect();
    Ok(Json(json!({ "categories": categories })))
}

pub async fn list_admin(State(state): State<AppState>, user: AuthUser) -> ApiResult<Json<Value>> {
    user.require(permissions::POST_CATEGORY_MANAGE)?;
    let rows = repo::list_categories(&state.db, true).await?;
    let categories: Vec<CategoryView> = rows
        .into_iter()
        .map(|row| CategoryView::from_row(row, Some(&user)))
        .collect();
    Ok(Json(json!({ "categories": categories })))
}

#[derive(Deserialize)]
pub struct CreateCategoryRequest {
    pub slug: String,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub required_permission: Option<String>,
    #[serde(default)]
    pub sort_order: Option<i32>,
    #[serde(default)]
    pub is_active: Option<bool>,
}

pub async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<CreateCategoryRequest>,
) -> ApiResult<Json<Value>> {
    user.require(permissions::POST_CATEGORY_MANAGE)?;

    let slug = validate_slug(&req.slug)?;
    if repo::category_by_slug(&state.db, &slug).await?.is_some() {
        return Err(ApiError::conflict("板块 slug 已存在"));
    }
    let name = content::normalize_text(&req.name, "板块名称", 1, 30)?;
    let description = match req.description.as_deref() {
        Some(value) => content::normalize_text(value, "板块说明", 0, 200)?,
        None => String::new(),
    };
    let icon = match req.icon.as_deref() {
        Some(value) => content::normalize_text(value, "板块图标", 0, 16)?,
        None => String::new(),
    };
    let required_permission =
        validate_required_permission(&state, req.required_permission.as_deref()).await?;
    let sort_order = req.sort_order.unwrap_or(100);
    let is_active = req.is_active.unwrap_or(true);

    let row = repo::create_category(
        &state.db,
        NewCategory {
            slug: &slug,
            name: &name,
            description: &description,
            icon: &icon,
            required_permission: required_permission.as_deref(),
            sort_order,
            is_active,
        },
    )
    .await?;

    audit_best_effort(
        &state,
        &user.id,
        repo::AUDIT_POST_CATEGORY_MANAGED,
        &row.id,
        json!({ "action": "created", "after": &row }),
    )
    .await;

    Ok(Json(json!({
        "category": CategoryView::from_row(row, Some(&user)),
    })))
}

fn deserialize_double_option<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

#[derive(Deserialize)]
pub struct UpdateCategoryRequest {
    #[serde(default)]
    pub slug: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
    /// 省略 = 不修改；`null` 或空字符串 = 清空额外权限要求。
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub required_permission: Option<Option<String>>,
    #[serde(default)]
    pub sort_order: Option<i32>,
    #[serde(default)]
    pub is_active: Option<bool>,
}

pub async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
    Json(req): Json<UpdateCategoryRequest>,
) -> ApiResult<Json<Value>> {
    user.require(permissions::POST_CATEGORY_MANAGE)?;
    let id = parse_uuid_field(&id, "板块 ID")?;
    let existing = repo::category_by_id(&state.db, &id)
        .await?
        .ok_or_else(|| ApiError::not_found("板块不存在"))?;

    if let Some(slug) = req.slug.as_deref() {
        if slug.trim() != existing.slug {
            return Err(ApiError::bad_request("板块 slug 创建后不可修改"));
        }
    }

    let mut patch = CategoryPatch::default();
    if let Some(name) = req.name.as_deref() {
        patch.name = Some(content::normalize_text(name, "板块名称", 1, 30)?);
    }
    if let Some(description) = req.description.as_deref() {
        patch.description = Some(content::normalize_text(description, "板块说明", 0, 200)?);
    }
    if let Some(icon) = req.icon.as_deref() {
        patch.icon = Some(content::normalize_text(icon, "板块图标", 0, 16)?);
    }
    if let Some(required) = req.required_permission {
        patch.required_permission =
            Some(validate_required_permission(&state, required.as_deref()).await?);
    }
    if let Some(sort_order) = req.sort_order {
        patch.sort_order = Some(sort_order);
    }
    if let Some(is_active) = req.is_active {
        patch.is_active = Some(is_active);
    }
    if patch.is_empty() {
        return Err(ApiError::bad_request("没有需要更新的字段"));
    }

    let updated = repo::update_category(&state.db, &id, patch)
        .await?
        .ok_or_else(|| ApiError::not_found("板块不存在"))?;

    audit_best_effort(
        &state,
        &user.id,
        repo::AUDIT_POST_CATEGORY_MANAGED,
        &updated.id,
        json!({ "action": "updated", "before": &existing, "after": &updated }),
    )
    .await;

    Ok(Json(json!({
        "category": CategoryView::from_row(updated, Some(&user)),
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_slug_matches_database_constraint() {
        assert_eq!(validate_slug("guide").unwrap(), "guide");
        assert_eq!(validate_slug("a1-b2").unwrap(), "a1-b2");
        assert!(validate_slug("").is_err());
        assert!(validate_slug("Guide").is_err());
        assert!(validate_slug("-guide").is_err());
        assert!(validate_slug("guide_1").is_err());
        assert!(validate_slug(&"a".repeat(33)).is_err());
        assert!(validate_slug(&"a".repeat(32)).is_ok());
    }

    #[test]
    fn update_request_distinguishes_missing_and_null_required_permission() {
        let missing: UpdateCategoryRequest = serde_json::from_str(r#"{"name":"新名称"}"#).unwrap();
        assert!(missing.required_permission.is_none());

        let cleared: UpdateCategoryRequest =
            serde_json::from_str(r#"{"required_permission":null}"#).unwrap();
        assert_eq!(cleared.required_permission, Some(None));

        let set: UpdateCategoryRequest =
            serde_json::from_str(r#"{"required_permission":"post:announce"}"#).unwrap();
        assert_eq!(
            set.required_permission,
            Some(Some("post:announce".to_string()))
        );
    }
}
