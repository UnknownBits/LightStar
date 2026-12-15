//! 用户笔记。

use super::sql;
use crate::db::Db;
use crate::error::ApiResult;
use crate::models::NoteRow;

const NOTES: &str = "user_notes";

const NOTE_COLUMNS: &str = r#"
    id, owner_id::text AS owner_id, title, content, pinned,
    to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at,
    to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS updated_at
"#;

pub async fn notes_for_user(db: &Db, user_id: &str) -> ApiResult<Vec<NoteRow>> {
    Ok(sqlx::query_as::<_, NoteRow>(sql(format!(
        "SELECT {NOTE_COLUMNS} FROM {NOTES} \
         WHERE owner_id = $1::uuid ORDER BY pinned DESC, updated_at DESC, id DESC"
    )))
    .bind(user_id)
    .fetch_all(db.pool())
    .await?)
}

pub async fn create_note(db: &Db, user_id: &str, title: &str, content: &str) -> ApiResult<NoteRow> {
    Ok(sqlx::query_as::<_, NoteRow>(sql(format!(
        "INSERT INTO {NOTES} (owner_id, title, content) \
         VALUES ($1::uuid, $2, $3) RETURNING {NOTE_COLUMNS}"
    )))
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
    Ok(sqlx::query_as::<_, NoteRow>(sql(format!(
        "UPDATE {NOTES} \
         SET title = COALESCE($1, title), \
             content = COALESCE($2, content), \
             pinned = COALESCE($3, pinned), \
             updated_at = now() \
         WHERE id = $4 AND owner_id = $5::uuid RETURNING {NOTE_COLUMNS}"
    )))
    .bind(patch.title.as_deref())
    .bind(patch.content.as_deref())
    .bind(patch.pinned)
    .bind(id)
    .bind(user_id)
    .fetch_optional(db.pool())
    .await?)
}

pub async fn delete_note(db: &Db, user_id: &str, id: i64) -> ApiResult<bool> {
    let deleted: Option<i64> = sqlx::query_scalar(
        "DELETE FROM user_notes WHERE id = $1 AND owner_id = $2::uuid RETURNING id",
    )
    .bind(id)
    .bind(user_id)
    .fetch_optional(db.pool())
    .await?;
    Ok(deleted.is_some())
}

pub async fn note_stats(db: &Db, user_id: &str) -> ApiResult<(i64, i64)> {
    let (notes, pinned): (i64, i64) = sqlx::query_as(
        "SELECT count(*), count(*) FILTER (WHERE pinned)
         FROM user_notes WHERE owner_id = $1::uuid",
    )
    .bind(user_id)
    .fetch_one(db.pool())
    .await?;
    Ok((notes, pinned))
}
