//! 帖子板块。
//!
//! 板块不做物理删除：停用只影响新帖与迁入，已有帖子继续可见。
//! `slug` 创建后不可修改，拒绝逻辑在 API 层。

use serde::Serialize;

use super::sql;
use crate::db::Db;
use crate::error::ApiResult;

const CATEGORIES: &str = "post_categories";

const CATEGORY_COLUMNS: &str = r#"
    id::text AS id,
    slug,
    name,
    description,
    icon,
    required_permission,
    sort_order,
    is_active,
    to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at,
    to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS updated_at
"#;

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct CategoryRow {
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
}

/// 列出板块。公开接口只返回启用项；管理端包含停用项。
pub async fn list_categories(db: &Db, include_inactive: bool) -> ApiResult<Vec<CategoryRow>> {
    let filter = if include_inactive {
        ""
    } else {
        "WHERE is_active"
    };
    Ok(sqlx::query_as::<_, CategoryRow>(sql(format!(
        "SELECT {CATEGORY_COLUMNS} FROM {CATEGORIES} {filter} \
         ORDER BY sort_order ASC, created_at ASC, id ASC"
    )))
    .fetch_all(db.pool())
    .await?)
}

pub async fn category_by_id(db: &Db, id: &str) -> ApiResult<Option<CategoryRow>> {
    Ok(sqlx::query_as::<_, CategoryRow>(sql(format!(
        "SELECT {CATEGORY_COLUMNS} FROM {CATEGORIES} WHERE id = $1::uuid LIMIT 1"
    )))
    .bind(id)
    .fetch_optional(db.pool())
    .await?)
}

pub async fn category_by_slug(db: &Db, slug: &str) -> ApiResult<Option<CategoryRow>> {
    Ok(sqlx::query_as::<_, CategoryRow>(sql(format!(
        "SELECT {CATEGORY_COLUMNS} FROM {CATEGORIES} WHERE slug = $1 LIMIT 1"
    )))
    .bind(slug)
    .fetch_optional(db.pool())
    .await?)
}

pub struct NewCategory<'a> {
    pub slug: &'a str,
    pub name: &'a str,
    pub description: &'a str,
    pub icon: &'a str,
    pub required_permission: Option<&'a str>,
    pub sort_order: i32,
    pub is_active: bool,
}

pub async fn create_category(db: &Db, new: NewCategory<'_>) -> ApiResult<CategoryRow> {
    Ok(sqlx::query_as::<_, CategoryRow>(sql(format!(
        "INSERT INTO {CATEGORIES} \
             (slug, name, description, icon, required_permission, sort_order, is_active) \
         VALUES ($1, $2, $3, $4, $5, $6, $7) \
         RETURNING {CATEGORY_COLUMNS}"
    )))
    .bind(new.slug)
    .bind(new.name)
    .bind(new.description)
    .bind(new.icon)
    .bind(new.required_permission)
    .bind(new.sort_order)
    .bind(new.is_active)
    .fetch_one(db.pool())
    .await?)
}

/// 板块更新字段；`required_permission` 用双层 Option 区分「不修改」与「清空」。
#[derive(Debug, Default)]
pub struct CategoryPatch {
    pub name: Option<String>,
    pub description: Option<String>,
    pub icon: Option<String>,
    pub required_permission: Option<Option<String>>,
    pub sort_order: Option<i32>,
    pub is_active: Option<bool>,
}

impl CategoryPatch {
    pub fn is_empty(&self) -> bool {
        self.name.is_none()
            && self.description.is_none()
            && self.icon.is_none()
            && self.required_permission.is_none()
            && self.sort_order.is_none()
            && self.is_active.is_none()
    }
}

pub async fn update_category(
    db: &Db,
    id: &str,
    patch: CategoryPatch,
) -> ApiResult<Option<CategoryRow>> {
    let set_required = patch.required_permission.is_some();
    let required = patch
        .required_permission
        .as_ref()
        .and_then(|value| value.as_deref());
    Ok(sqlx::query_as::<_, CategoryRow>(sql(format!(
        "UPDATE {CATEGORIES} SET \
             name = COALESCE($2, name), \
             description = COALESCE($3, description), \
             icon = COALESCE($4, icon), \
             required_permission = CASE WHEN $5 THEN $6::text ELSE required_permission END, \
             sort_order = COALESCE($7, sort_order), \
             is_active = COALESCE($8, is_active), \
             updated_at = now() \
         WHERE id = $1::uuid \
         RETURNING {CATEGORY_COLUMNS}"
    )))
    .bind(id)
    .bind(patch.name.as_deref())
    .bind(patch.description.as_deref())
    .bind(patch.icon.as_deref())
    .bind(set_required)
    .bind(required)
    .bind(patch.sort_order)
    .bind(patch.is_active)
    .fetch_optional(db.pool())
    .await?)
}
