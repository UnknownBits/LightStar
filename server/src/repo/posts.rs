//! 帖子读写、游标分页与状态变更。
//!
//! 可见性、权限与状态迁移判定在 API 层；这里只负责 SQL。
//! 对外时间格式到秒，游标另用微秒精度字段，避免同一秒内的多条帖子分页漏行。

use super::sql;
use crate::db::Db;
use crate::error::ApiResult;

const POST_COLUMNS: &str = r#"
    p.id::text AS id,
    p.category_id::text AS category_id,
    c.slug AS category_slug,
    c.name AS category_name,
    c.icon AS category_icon,
    p.author_id::text AS author_id,
    u.display_name AS author_name,
    p.title,
    p.content,
    p.excerpt,
    p.status,
    p.pinned,
    p.featured,
    p.comments_locked,
    p.moderation_note,
    to_char(p.deleted_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS deleted_at,
    to_char(p.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at,
    to_char(p.updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS updated_at,
    to_char(p.last_activity_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS last_activity_at,
    to_char(p.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.US"Z"') AS created_at_exact,
    to_char(p.last_activity_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.US"Z"') AS activity_at_exact,
    (SELECT count(*) FROM post_comments pc
      WHERE pc.post_id = p.id AND pc.status = 'published') AS comment_count
"#;

const POST_FROM: &str = "FROM posts p \
    JOIN post_categories c ON c.id = p.category_id \
    LEFT JOIN app_users u ON u.id = p.author_id";

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct PostRecord {
    pub id: String,
    pub category_id: String,
    pub category_slug: String,
    pub category_name: String,
    pub category_icon: String,
    pub author_id: Option<String>,
    pub author_name: Option<String>,
    pub title: String,
    pub content: String,
    pub excerpt: String,
    pub status: String,
    pub pinned: bool,
    pub featured: bool,
    pub comments_locked: bool,
    pub moderation_note: Option<String>,
    pub deleted_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub last_activity_at: String,
    pub created_at_exact: String,
    pub activity_at_exact: String,
    pub comment_count: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PostSort {
    Latest,
    Active,
}

impl PostSort {
    fn time_col(self) -> &'static str {
        match self {
            Self::Latest => "p.created_at",
            Self::Active => "p.last_activity_at",
        }
    }

    pub fn exact_time(self, record: &PostRecord) -> &str {
        match self {
            Self::Latest => &record.created_at_exact,
            Self::Active => &record.activity_at_exact,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PostCursor {
    pub pinned: bool,
    pub time: String,
    pub id: String,
}

/// 列表游标条件：`(pinned DESC, time DESC, id DESC)` 的 strictly-after 比较。
/// 绑定参数 `$pinned` 为空时表示首页。
fn cursor_condition(
    time_col: &str,
    pinned_param: &str,
    time_param: &str,
    id_param: &str,
) -> String {
    format!(
        "({pinned_param}::boolean IS NULL OR \
          p.pinned < {pinned_param}::boolean OR \
          (p.pinned = {pinned_param}::boolean AND \
           ({time_col} < {time_param}::text::timestamptz OR \
            ({time_col} = {time_param}::text::timestamptz AND p.id < {id_param}::uuid))))"
    )
}

pub struct PublicPostFilter<'a> {
    pub category_slug: Option<&'a str>,
    pub author_id: Option<&'a str>,
    /// 仅返回该用户关注的人发布的帖子（关注动态）。
    pub following_of: Option<&'a str>,
    pub sort: PostSort,
    pub cursor: Option<&'a PostCursor>,
    /// SQL 实际取回条数（调用方传 limit + 1 以判断是否有下一页）。
    pub limit: i64,
}

pub async fn list_public_posts(
    db: &Db,
    filter: PublicPostFilter<'_>,
) -> ApiResult<Vec<PostRecord>> {
    let time_col = filter.sort.time_col();
    let cursor_sql = cursor_condition(time_col, "$3", "$4", "$5");
    let query = format!(
        "SELECT {POST_COLUMNS} {POST_FROM} \
         WHERE p.status = 'published' \
           AND ($1::text IS NULL OR c.slug = $1::text) \
           AND ($2::uuid IS NULL OR p.author_id = $2::uuid) \
           AND ($7::uuid IS NULL OR p.author_id IN \
               (SELECT f.followee_id FROM user_follows f WHERE f.follower_id = $7::uuid)) \
           AND {cursor_sql} \
         ORDER BY p.pinned DESC, {time_col} DESC, p.id DESC \
         LIMIT $6"
    );
    let (pinned, time, id) = match filter.cursor {
        Some(cursor) => (
            Some(cursor.pinned),
            Some(cursor.time.as_str()),
            Some(cursor.id.as_str()),
        ),
        None => (None, None, None),
    };
    Ok(sqlx::query_as::<_, PostRecord>(sql(query))
        .bind(filter.category_slug)
        .bind(filter.author_id)
        .bind(pinned)
        .bind(time)
        .bind(id)
        .bind(filter.limit)
        .bind(filter.following_of)
        .fetch_all(db.pool())
        .await?)
}

/// 自己的帖子：包含已发布与被隐藏的，不包含已删除的。
pub async fn list_user_posts(
    db: &Db,
    author_id: &str,
    sort: PostSort,
    cursor: Option<&PostCursor>,
    limit: i64,
) -> ApiResult<Vec<PostRecord>> {
    let time_col = sort.time_col();
    let cursor_sql = cursor_condition(time_col, "$2", "$3", "$4");
    let query = format!(
        "SELECT {POST_COLUMNS} {POST_FROM} \
         WHERE p.author_id = $1::uuid AND p.status IN ('published', 'hidden') \
           AND {cursor_sql} \
         ORDER BY p.pinned DESC, {time_col} DESC, p.id DESC \
         LIMIT $5"
    );
    let (pinned, time, id) = match cursor {
        Some(cursor) => (
            Some(cursor.pinned),
            Some(cursor.time.as_str()),
            Some(cursor.id.as_str()),
        ),
        None => (None, None, None),
    };
    Ok(sqlx::query_as::<_, PostRecord>(sql(query))
        .bind(author_id)
        .bind(pinned)
        .bind(time)
        .bind(id)
        .bind(limit)
        .fetch_all(db.pool())
        .await?)
}

pub struct AdminPostFilter<'a> {
    pub status: Option<&'a str>,
    pub category_slug: Option<&'a str>,
    pub author_id: Option<&'a str>,
    pub sort: PostSort,
    pub cursor: Option<&'a PostCursor>,
    pub limit: i64,
}

pub async fn list_admin_posts(db: &Db, filter: AdminPostFilter<'_>) -> ApiResult<Vec<PostRecord>> {
    let time_col = filter.sort.time_col();
    let cursor_sql = cursor_condition(time_col, "$4", "$5", "$6");
    let query = format!(
        "SELECT {POST_COLUMNS} {POST_FROM} \
         WHERE ($1::text IS NULL OR p.status = $1::text) \
           AND ($2::text IS NULL OR c.slug = $2::text) \
           AND ($3::uuid IS NULL OR p.author_id = $3::uuid) \
           AND {cursor_sql} \
         ORDER BY p.pinned DESC, {time_col} DESC, p.id DESC \
         LIMIT $7"
    );
    let (pinned, time, id) = match filter.cursor {
        Some(cursor) => (
            Some(cursor.pinned),
            Some(cursor.time.as_str()),
            Some(cursor.id.as_str()),
        ),
        None => (None, None, None),
    };
    Ok(sqlx::query_as::<_, PostRecord>(sql(query))
        .bind(filter.status)
        .bind(filter.category_slug)
        .bind(filter.author_id)
        .bind(pinned)
        .bind(time)
        .bind(id)
        .bind(filter.limit)
        .fetch_all(db.pool())
        .await?)
}

pub async fn post_by_id(db: &Db, id: &str) -> ApiResult<Option<PostRecord>> {
    Ok(sqlx::query_as::<_, PostRecord>(sql(format!(
        "SELECT {POST_COLUMNS} {POST_FROM} WHERE p.id = $1::uuid LIMIT 1"
    )))
    .bind(id)
    .fetch_optional(db.pool())
    .await?)
}

pub async fn insert_post(
    db: &Db,
    author_id: &str,
    category_id: &str,
    title: &str,
    content: &str,
    excerpt: &str,
) -> ApiResult<String> {
    Ok(sqlx::query_scalar(
        "INSERT INTO posts (category_id, author_id, title, content, excerpt) \
         VALUES ($1::uuid, $2::uuid, $3, $4, $5) \
         RETURNING id::text",
    )
    .bind(category_id)
    .bind(author_id)
    .bind(title)
    .bind(content)
    .bind(excerpt)
    .fetch_one(db.pool())
    .await?)
}

/// 作者编辑：只更新传入字段；`updated_at` 只在作者编辑时刷新。
pub async fn update_post_fields(
    db: &Db,
    id: &str,
    title: Option<&str>,
    content: Option<&str>,
    excerpt: Option<&str>,
    category_id: Option<&str>,
) -> ApiResult<()> {
    sqlx::query(
        "UPDATE posts SET \
             title = COALESCE($2, title), \
             content = COALESCE($3, content), \
             excerpt = COALESCE($4, excerpt), \
             category_id = COALESCE($5::uuid, category_id), \
             updated_at = now(), \
             last_activity_at = now() \
         WHERE id = $1::uuid",
    )
    .bind(id)
    .bind(title)
    .bind(content)
    .bind(excerpt)
    .bind(category_id)
    .execute(db.pool())
    .await?;
    Ok(())
}

pub async fn set_post_pinned(db: &Db, id: &str, pinned: bool) -> ApiResult<()> {
    sqlx::query("UPDATE posts SET pinned = $2 WHERE id = $1::uuid")
        .bind(id)
        .bind(pinned)
        .execute(db.pool())
        .await?;
    Ok(())
}

pub async fn set_post_featured(db: &Db, id: &str, featured: bool) -> ApiResult<()> {
    sqlx::query("UPDATE posts SET featured = $2 WHERE id = $1::uuid")
        .bind(id)
        .bind(featured)
        .execute(db.pool())
        .await?;
    Ok(())
}

pub async fn set_post_comments_locked(db: &Db, id: &str, locked: bool) -> ApiResult<()> {
    sqlx::query("UPDATE posts SET comments_locked = $2 WHERE id = $1::uuid")
        .bind(id)
        .bind(locked)
        .execute(db.pool())
        .await?;
    Ok(())
}

pub async fn hide_post(db: &Db, id: &str, note: Option<&str>) -> ApiResult<()> {
    sqlx::query(
        "UPDATE posts SET status = 'hidden', moderation_note = $2, deleted_at = NULL \
         WHERE id = $1::uuid",
    )
    .bind(id)
    .bind(note)
    .execute(db.pool())
    .await?;
    Ok(())
}

/// 恢复：隐藏或已删除 → 已发布，清空删除时间与处理说明。
pub async fn restore_post(db: &Db, id: &str) -> ApiResult<()> {
    sqlx::query(
        "UPDATE posts \
         SET status = 'published', deleted_at = NULL, moderation_note = NULL \
         WHERE id = $1::uuid",
    )
    .bind(id)
    .execute(db.pool())
    .await?;
    Ok(())
}

pub async fn soft_delete_post(db: &Db, id: &str) -> ApiResult<()> {
    sqlx::query("UPDATE posts SET status = 'deleted', deleted_at = now() WHERE id = $1::uuid")
        .bind(id)
        .execute(db.pool())
        .await?;
    Ok(())
}
