//! 帖子评论（扁平评论）。

use super::sql;
use crate::db::Db;
use crate::error::{ApiError, ApiResult};

const COMMENT_COLUMNS: &str = r#"
    c.id::text AS id,
    c.post_id::text AS post_id,
    c.author_id::text AS author_id,
    u.display_name AS author_name,
    c.content,
    c.status,
    to_char(c.deleted_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS deleted_at,
    to_char(c.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at
"#;

const COMMENT_FROM: &str = "FROM post_comments c LEFT JOIN app_users u ON u.id = c.author_id";

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct CommentRecord {
    pub id: String,
    pub post_id: String,
    pub author_id: Option<String>,
    pub author_name: Option<String>,
    pub content: String,
    pub status: String,
    pub deleted_at: Option<String>,
    pub created_at: String,
}

/// 列出帖子的评论。普通读者与游客只看已发布评论；版主可看全部状态。
pub async fn comments_for_post(
    db: &Db,
    post_id: &str,
    include_all_statuses: bool,
) -> ApiResult<Vec<CommentRecord>> {
    let status_filter = if include_all_statuses {
        ""
    } else {
        "AND c.status = 'published'"
    };
    Ok(sqlx::query_as::<_, CommentRecord>(sql(format!(
        "SELECT {COMMENT_COLUMNS} {COMMENT_FROM} \
         WHERE c.post_id = $1::uuid {status_filter} \
         ORDER BY c.created_at ASC, c.id ASC"
    )))
    .bind(post_id)
    .fetch_all(db.pool())
    .await?)
}

pub async fn comment_by_id(
    db: &Db,
    post_id: &str,
    comment_id: &str,
) -> ApiResult<Option<CommentRecord>> {
    Ok(sqlx::query_as::<_, CommentRecord>(sql(format!(
        "SELECT {COMMENT_COLUMNS} {COMMENT_FROM} \
         WHERE c.id = $1::uuid AND c.post_id = $2::uuid LIMIT 1"
    )))
    .bind(comment_id)
    .bind(post_id)
    .fetch_optional(db.pool())
    .await?)
}

/// 写入评论并同步刷新帖子的最近活动时间（同一事务）。
pub async fn insert_comment(
    db: &Db,
    post_id: &str,
    author_id: &str,
    content: &str,
) -> ApiResult<CommentRecord> {
    let mut tx = db.pool().begin().await?;
    let id: String = sqlx::query_scalar(
        "INSERT INTO post_comments (post_id, author_id, content) \
         VALUES ($1::uuid, $2::uuid, $3) RETURNING id::text",
    )
    .bind(post_id)
    .bind(author_id)
    .bind(content)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query("UPDATE posts SET last_activity_at = now() WHERE id = $1::uuid")
        .bind(post_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;

    comment_by_id(db, post_id, &id)
        .await?
        .ok_or_else(|| ApiError::internal("读取新评论失败"))
}

pub async fn soft_delete_comment(db: &Db, id: &str) -> ApiResult<()> {
    sqlx::query(
        "UPDATE post_comments SET status = 'deleted', deleted_at = now() WHERE id = $1::uuid",
    )
    .bind(id)
    .execute(db.pool())
    .await?;
    Ok(())
}

pub async fn hide_comment(db: &Db, id: &str) -> ApiResult<()> {
    sqlx::query(
        "UPDATE post_comments SET status = 'hidden', deleted_at = NULL WHERE id = $1::uuid",
    )
    .bind(id)
    .execute(db.pool())
    .await?;
    Ok(())
}

pub async fn restore_comment(db: &Db, id: &str) -> ApiResult<()> {
    sqlx::query(
        "UPDATE post_comments SET status = 'published', deleted_at = NULL WHERE id = $1::uuid",
    )
    .bind(id)
    .execute(db.pool())
    .await?;
    Ok(())
}
