use serde_json::{json, Value};
use uuid::Uuid;

use crate::db::Db;
use crate::error::ApiResult;
use crate::models::{NoteRow, PasskeyRow, UserRow};

const USERS: &str = "app_users";
const PASSKEYS: &str = "user_passkeys";
const NOTES: &str = "user_notes";

// 时间列在库里是 timestamptz，读出来统一转成前端使用的 ISO 8601 字符串。
const USER_COLUMNS: &str = r#"
    id, email, display_name, password_hash,
    to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at,
    to_char(last_login_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS last_login_at
"#;

const PASSKEY_COLUMNS: &str = r#"
    id, user_id, label, public_key, sign_count, transports,
    to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at,
    to_char(last_used_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS last_used_at
"#;

const NOTE_COLUMNS: &str = r#"
    id, owner_id, title, content, pinned,
    to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at,
    to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS updated_at
"#;

pub async fn user_by_email(db: &Db, email: &str) -> ApiResult<Option<UserRow>> {
    let sql = format!("SELECT {USER_COLUMNS} FROM {USERS} WHERE email = $1 LIMIT 1");
    Ok(sqlx::query_as::<_, UserRow>(&sql)
        .bind(email)
        .fetch_optional(db.pool())
        .await?)
}

pub async fn user_by_id(db: &Db, id: &str) -> ApiResult<Option<UserRow>> {
    let sql = format!("SELECT {USER_COLUMNS} FROM {USERS} WHERE id = $1 LIMIT 1");
    Ok(sqlx::query_as::<_, UserRow>(&sql)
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
    let sql = format!(
        "INSERT INTO {USERS} (id, email, display_name, password_hash)
         VALUES ($1, $2, $3, $4)
         RETURNING {USER_COLUMNS}"
    );
    Ok(sqlx::query_as::<_, UserRow>(&sql)
        .bind(Uuid::new_v4().to_string())
        .bind(email)
        .bind(display_name)
        .bind(password_hash)
        .fetch_one(db.pool())
        .await?)
}

pub async fn touch_login(db: &Db, id: &str) -> ApiResult<()> {
    sqlx::query("UPDATE app_users SET last_login_at = now() WHERE id = $1")
        .bind(id)
        .execute(db.pool())
        .await?;
    Ok(())
}

pub async fn passkeys_for_user(db: &Db, user_id: &str) -> ApiResult<Vec<PasskeyRow>> {
    let sql = format!(
        "SELECT {PASSKEY_COLUMNS} FROM {PASSKEYS}
         WHERE user_id = $1
         ORDER BY created_at ASC, id ASC"
    );
    Ok(sqlx::query_as::<_, PasskeyRow>(&sql)
        .bind(user_id)
        .fetch_all(db.pool())
        .await?)
}

pub async fn passkey_by_id(db: &Db, credential_id: &str) -> ApiResult<Option<PasskeyRow>> {
    let sql = format!("SELECT {PASSKEY_COLUMNS} FROM {PASSKEYS} WHERE id = $1 LIMIT 1");
    Ok(sqlx::query_as::<_, PasskeyRow>(&sql)
        .bind(credential_id)
        .fetch_optional(db.pool())
        .await?)
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_passkey(
    db: &Db,
    id: &str,
    user_id: &str,
    label: &str,
    public_key: &str,
    sign_count: i64,
    transports: Option<&str>,
) -> ApiResult<PasskeyRow> {
    let sql = format!(
        "INSERT INTO {PASSKEYS}
            (id, user_id, label, public_key, sign_count, transports)
         VALUES ($1, $2, $3, $4, $5, $6)
         RETURNING {PASSKEY_COLUMNS}"
    );
    Ok(sqlx::query_as::<_, PasskeyRow>(&sql)
        .bind(id)
        .bind(user_id)
        .bind(label)
        .bind(public_key)
        .bind(sign_count)
        .bind(transports)
        .fetch_one(db.pool())
        .await?)
}

pub async fn update_passkey(db: &Db, id: &str, sign_count: i64) -> ApiResult<()> {
    sqlx::query("UPDATE user_passkeys SET sign_count = $2, last_used_at = now() WHERE id = $1")
        .bind(id)
        .bind(sign_count)
        .execute(db.pool())
        .await?;
    Ok(())
}

pub async fn delete_passkey(db: &Db, id: &str, user_id: &str) -> ApiResult<bool> {
    let deleted: Option<String> =
        sqlx::query_scalar("DELETE FROM user_passkeys WHERE id = $1 AND user_id = $2 RETURNING id")
            .bind(id)
            .bind(user_id)
            .fetch_optional(db.pool())
            .await?;
    Ok(deleted.is_some())
}

pub async fn count_passkeys(db: &Db, user_id: &str) -> ApiResult<usize> {
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM user_passkeys WHERE user_id = $1")
        .bind(user_id)
        .fetch_one(db.pool())
        .await?;
    Ok(count as usize)
}

pub async fn notes_for_user(db: &Db, user_id: &str) -> ApiResult<Vec<NoteRow>> {
    let sql = format!(
        "SELECT {NOTE_COLUMNS} FROM {NOTES}
         WHERE owner_id = $1
         ORDER BY pinned DESC, updated_at DESC, id DESC"
    );
    Ok(sqlx::query_as::<_, NoteRow>(&sql)
        .bind(user_id)
        .fetch_all(db.pool())
        .await?)
}

pub async fn create_note(db: &Db, user_id: &str, title: &str, content: &str) -> ApiResult<NoteRow> {
    let sql = format!(
        "INSERT INTO {NOTES} (owner_id, title, content)
         VALUES ($1, $2, $3)
         RETURNING {NOTE_COLUMNS}"
    );
    Ok(sqlx::query_as::<_, NoteRow>(&sql)
        .bind(user_id)
        .bind(title)
        .bind(content)
        .fetch_one(db.pool())
        .await?)
}

/// 笔记更新字段；`None` 表示保持原值。
#[derive(Debug, Default)]
pub struct NotePatch {
    pub title: Option<String>,
    pub content: Option<String>,
    pub pinned: Option<bool>,
}

pub async fn update_note(
    db: &Db,
    user_id: &str,
    id: i64,
    patch: NotePatch,
) -> ApiResult<Option<NoteRow>> {
    let sql = format!(
        "UPDATE {NOTES}
         SET title = COALESCE($1, title),
             content = COALESCE($2, content),
             pinned = COALESCE($3, pinned),
             updated_at = now()
         WHERE id = $4 AND owner_id = $5
         RETURNING {NOTE_COLUMNS}"
    );
    Ok(sqlx::query_as::<_, NoteRow>(&sql)
        .bind(patch.title.as_deref())
        .bind(patch.content.as_deref())
        .bind(patch.pinned)
        .bind(id)
        .bind(user_id)
        .fetch_optional(db.pool())
        .await?)
}

pub async fn delete_note(db: &Db, user_id: &str, id: i64) -> ApiResult<bool> {
    let deleted: Option<i64> =
        sqlx::query_scalar("DELETE FROM user_notes WHERE id = $1 AND owner_id = $2 RETURNING id")
            .bind(id)
            .bind(user_id)
            .fetch_optional(db.pool())
            .await?;
    Ok(deleted.is_some())
}

pub async fn note_stats(db: &Db, user_id: &str) -> ApiResult<(i64, i64)> {
    let (notes, pinned): (i64, i64) = sqlx::query_as(
        "SELECT count(*), count(*) FILTER (WHERE pinned)
         FROM user_notes WHERE owner_id = $1",
    )
    .bind(user_id)
    .fetch_one(db.pool())
    .await?;
    Ok((notes, pinned))
}

/// 给用户列表接口用的汇总行。
#[derive(Debug, sqlx::FromRow)]
pub struct UserListRow {
    pub id: String,
    pub email: String,
    pub display_name: String,
    pub created_at: Option<String>,
    pub last_login_at: Option<String>,
    pub has_password: bool,
    pub passkey_count: i64,
}

pub async fn list_users(db: &Db) -> ApiResult<Vec<Value>> {
    let rows: Vec<UserListRow> = sqlx::query_as(
        r#"
        SELECT
            u.id,
            u.email,
            u.display_name,
            to_char(u.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at,
            to_char(u.last_login_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS last_login_at,
            (u.password_hash IS NOT NULL) AS has_password,
            (SELECT count(*) FROM user_passkeys p WHERE p.user_id = u.id) AS passkey_count
        FROM app_users u
        ORDER BY u.created_at ASC, u.id ASC
        "#,
    )
    .fetch_all(db.pool())
    .await?;

    Ok(rows
        .into_iter()
        .map(|row| {
            json!({
                "id": row.id,
                "email": row.email,
                "display_name": row.display_name,
                "created_at": row.created_at,
                "last_login_at": row.last_login_at,
                "has_password": row.has_password,
                "passkey_count": row.passkey_count,
            })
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
}

/// 按 ID 查询用户公开资料，不存在时返回 `None`。
pub async fn public_profile(db: &Db, user_id: &str) -> ApiResult<Option<PublicProfileRow>> {
    let sql = r#"
        SELECT
            id,
            display_name,
            to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at,
            to_char(last_login_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS last_login_at
        FROM app_users
        WHERE id = $1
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
        sqlx::query_scalar("DELETE FROM app_users WHERE id = $1 RETURNING id")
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
         WHERE id = $3
         RETURNING id",
    )
    .bind(display_name)
    .bind(email)
    .bind(user_id)
    .fetch_optional(db.pool())
    .await?;
    Ok(updated.is_some())
}
