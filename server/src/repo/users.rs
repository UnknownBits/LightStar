//! 用户账户的读写。

use serde_json::{json, Value};
use uuid::Uuid;

use super::sql;
use crate::db::Db;
use crate::error::ApiResult;
use crate::models::{AccountStatus, UserRow};

const USERS: &str = "app_users";

// 时间列在库里是 timestamptz，读出来统一转成前端使用的 ISO 8601 字符串。
// 用户相关 ID 在库里是 UUID，读出来转成 String 交给 Rust / HTTP 层。
// 写回时用 $n::uuid（与 aaguid 的写法一致），因此 Rust 侧无需引入 sqlx 的 uuid feature。
const USER_COLUMNS: &str = r#"
    id::text AS id, email, display_name, password_hash, status,
    to_char(email_verified_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS email_verified_at,
    to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at,
    to_char(last_login_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS last_login_at
"#;

pub async fn user_by_email(db: &Db, email: &str) -> ApiResult<Option<UserRow>> {
    Ok(sqlx::query_as::<_, UserRow>(sql(format!(
        "SELECT {USER_COLUMNS} FROM {USERS} WHERE email = $1 LIMIT 1"
    )))
    .bind(email)
    .fetch_optional(db.pool())
    .await?)
}

pub async fn user_by_id(db: &Db, id: &str) -> ApiResult<Option<UserRow>> {
    Ok(sqlx::query_as::<_, UserRow>(sql(format!(
        "SELECT {USER_COLUMNS} FROM {USERS} WHERE id = $1::uuid LIMIT 1"
    )))
    .bind(id)
    .fetch_optional(db.pool())
    .await?)
}

pub async fn create_user(
    db: &Db,
    email: &str,
    display_name: &str,
    password_hash: Option<&str>,
) -> ApiResult<UserRow> {
    Ok(sqlx::query_as::<_, UserRow>(sql(format!(
        "INSERT INTO {USERS} (id, email, display_name, password_hash, status) \
         VALUES ($1::uuid, $2, $3, $4, $5) RETURNING {USER_COLUMNS}"
    )))
    .bind(Uuid::new_v4().to_string())
    .bind(email)
    .bind(display_name)
    .bind(password_hash)
    .bind(AccountStatus::Unverified.as_str())
    .fetch_one(db.pool())
    .await?)
}

pub async fn touch_login(db: &Db, id: &str) -> ApiResult<()> {
    sqlx::query("UPDATE app_users SET last_login_at = now() WHERE id = $1::uuid")
        .bind(id)
        .execute(db.pool())
        .await?;
    Ok(())
}

/// 给用户列表接口用的汇总行。
#[derive(Debug, sqlx::FromRow)]
pub struct UserListRow {
    pub id: String,
    pub email: String,
    pub display_name: String,
    pub status: String,
    pub role: String,
    pub created_at: Option<String>,
    pub last_login_at: Option<String>,
    pub has_password: bool,
    pub passkey_count: i64,
}

/// 列出用户。调用方决定是否包含邮箱（由 `user:email:read` 决定）。
pub async fn list_users(db: &Db, include_email: bool) -> ApiResult<Vec<Value>> {
    let rows: Vec<UserListRow> = sqlx::query_as(
        r#"
        SELECT
            u.id::text AS id,
            u.email,
            u.display_name,
            u.status,
            COALESCE(ur.role, 'user') AS role,
            to_char(u.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at,
            to_char(u.last_login_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS last_login_at,
            (u.password_hash IS NOT NULL) AS has_password,
            (SELECT count(*) FROM user_passkeys p WHERE p.user_id = u.id) AS passkey_count
        FROM app_users u
        LEFT JOIN user_roles ur ON ur.user_id = u.id
        ORDER BY u.created_at ASC, u.id ASC
        "#,
    )
    .fetch_all(db.pool())
    .await?;

    Ok(rows
        .into_iter()
        .map(|row| {
            let mut item = json!({
                "id": row.id,
                "display_name": row.display_name,
                "status": AccountStatus::from_db(&row.status),
                "role": row.role,
                "created_at": row.created_at,
                "last_login_at": row.last_login_at,
                "has_password": row.has_password,
                "passkey_count": row.passkey_count,
            });
            // 邮箱属于敏感字段：只有具备 user:email:read 才返回，否则字段完全不出现在响应里。
            if include_email {
                item["email"] = json!(row.email);
            }
            item
        })
        .collect())
}

/// 用户主页展示资料。只含可公开字段；邮箱、密码哈希、密钥数量均不外泄。
#[derive(Debug, sqlx::FromRow)]
pub struct PublicProfileRow {
    pub id: String,
    pub display_name: String,
    pub created_at: Option<String>,
    pub last_login_at: Option<String>,
    pub followers_count: i64,
    pub following_count: i64,
}

/// 按 ID 查询用户公开资料，不存在时返回 `None`。
pub async fn public_profile(db: &Db, user_id: &str) -> ApiResult<Option<PublicProfileRow>> {
    let sql = r#"
        SELECT
            u.id::text AS id,
            u.display_name,
            to_char(u.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at,
            to_char(u.last_login_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS last_login_at,
            (SELECT count(*) FROM user_follows f WHERE f.followee_id = u.id) AS followers_count,
            (SELECT count(*) FROM user_follows f WHERE f.follower_id = u.id) AS following_count
        FROM app_users u
        WHERE u.id = $1::uuid
        LIMIT 1
    "#;
    Ok(sqlx::query_as::<_, PublicProfileRow>(sql)
        .bind(user_id)
        .fetch_optional(db.pool())
        .await?)
}

/// 删除用户；通行密钥与笔记由外键 `ON DELETE CASCADE` 一并清理。
pub async fn delete_user(db: &Db, user_id: &str) -> ApiResult<bool> {
    let deleted: Option<String> =
        sqlx::query_scalar("DELETE FROM app_users WHERE id = $1::uuid RETURNING id::text")
            .bind(user_id)
            .fetch_optional(db.pool())
            .await?;
    Ok(deleted.is_some())
}

pub async fn update_user(
    db: &Db,
    user_id: &str,
    display_name: Option<&str>,
    email: Option<&str>,
) -> ApiResult<bool> {
    let updated: Option<String> = sqlx::query_scalar(
        "UPDATE app_users
         SET display_name = COALESCE($1, display_name),
             email = COALESCE($2, email)
         WHERE id = $3::uuid
         RETURNING id::text",
    )
    .bind(display_name)
    .bind(email)
    .bind(user_id)
    .fetch_optional(db.pool())
    .await?;
    Ok(updated.is_some())
}
