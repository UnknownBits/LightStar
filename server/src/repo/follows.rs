//! 单向关注数据访问与关注 / 粉丝列表。

use super::friends::lock_pair;
use crate::db::Db;
use crate::error::{ApiError, ApiResult};

#[derive(Debug, Clone)]
pub struct FollowStatus {
    pub following: bool,
    pub followed_by: bool,
    pub mutual: bool,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct FollowUserRow {
    pub id: String,
    pub display_name: String,
    pub created_at_exact: String,
}

/// 关注用户；若任一方向存在黑名单返回 403。
pub async fn follow(db: &Db, follower: &str, followee: &str) -> ApiResult<()> {
    if follower == followee {
        return Err(ApiError::bad_request("不能关注自己"));
    }
    let mut tx = db.pool().begin().await?;
    lock_pair(&mut tx, follower, followee).await?;
    let blocked: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM friend_relationships \
         WHERE user_a = LEAST($1::uuid, $2::uuid) \
           AND user_b = GREATEST($1::uuid, $2::uuid) \
           AND status = 'blocked')",
    )
    .bind(follower)
    .bind(followee)
    .fetch_one(&mut *tx)
    .await?;
    if blocked {
        return Err(ApiError::forbidden("暂时无法关注该用户"));
    }
    sqlx::query(
        "INSERT INTO user_follows (follower_id, followee_id, created_at) \
         VALUES ($1::uuid, $2::uuid, now()) \
         ON CONFLICT DO NOTHING",
    )
    .bind(follower)
    .bind(followee)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// 取消关注：已是好友时返回 409，需先删除好友；否则删除自己的关注。
pub async fn unfollow(db: &Db, follower: &str, followee: &str) -> ApiResult<()> {
    if follower == followee {
        return Err(ApiError::bad_request("不能取消关注自己"));
    }
    let mut tx = db.pool().begin().await?;
    lock_pair(&mut tx, follower, followee).await?;
    let status: Option<String> = sqlx::query_scalar(
        "SELECT status FROM friend_relationships \
         WHERE user_a = LEAST($1::uuid, $2::uuid) \
           AND user_b = GREATEST($1::uuid, $2::uuid) \
         FOR UPDATE",
    )
    .bind(follower)
    .bind(followee)
    .fetch_optional(&mut *tx)
    .await?;
    if status.as_deref() == Some("accepted") {
        return Err(ApiError::conflict("已是好友，请先删除好友"));
    }
    sqlx::query("DELETE FROM user_follows WHERE follower_id = $1::uuid AND followee_id = $2::uuid")
        .bind(follower)
        .bind(followee)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

/// 查询当前用户与目标用户的关注关系（被拉黑时行已被删除，自然为 false）。
pub async fn follow_status(db: &Db, viewer: &str, target: &str) -> ApiResult<FollowStatus> {
    if viewer == target {
        return Ok(FollowStatus {
            following: false,
            followed_by: false,
            mutual: false,
        });
    }
    let following: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM user_follows \
         WHERE follower_id = $1::uuid AND followee_id = $2::uuid)",
    )
    .bind(viewer)
    .bind(target)
    .fetch_one(db.pool())
    .await?;
    let followed_by: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM user_follows \
         WHERE follower_id = $2::uuid AND followee_id = $1::uuid)",
    )
    .bind(viewer)
    .bind(target)
    .fetch_one(db.pool())
    .await?;
    Ok(FollowStatus {
        following,
        followed_by,
        mutual: following && followed_by,
    })
}

/// 目标用户的粉丝列表，按 `(created_at DESC, id DESC)` 游标分页。
pub async fn list_followers(
    db: &Db,
    user_id: &str,
    cursor: Option<(&str, &str)>,
    limit: i64,
) -> ApiResult<Vec<FollowUserRow>> {
    let cursor_time = cursor.map(|(time, _)| time);
    let cursor_id = cursor.map(|(_, id)| id);
    let rows = sqlx::query_as::<_, FollowUserRow>(
        r#"
        SELECT
            u.id::text AS id,
            u.display_name,
            to_char(f.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.US"Z"') AS created_at_exact
        FROM user_follows f
        JOIN app_users u ON u.id = f.follower_id
        WHERE f.followee_id = $1::uuid
          AND ($2::text IS NULL OR (f.created_at, f.follower_id) < ($2::text::timestamptz, $3::uuid))
        ORDER BY f.created_at DESC, f.follower_id DESC
        LIMIT $4
        "#,
    )
    .bind(user_id)
    .bind(cursor_time)
    .bind(cursor_id)
    .bind(limit)
    .fetch_all(db.pool())
    .await?;
    Ok(rows)
}

/// 目标用户的关注列表，按 `(created_at DESC, id DESC)` 游标分页。
pub async fn list_following(
    db: &Db,
    user_id: &str,
    cursor: Option<(&str, &str)>,
    limit: i64,
) -> ApiResult<Vec<FollowUserRow>> {
    let cursor_time = cursor.map(|(time, _)| time);
    let cursor_id = cursor.map(|(_, id)| id);
    let rows = sqlx::query_as::<_, FollowUserRow>(
        r#"
        SELECT
            u.id::text AS id,
            u.display_name,
            to_char(f.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.US"Z"') AS created_at_exact
        FROM user_follows f
        JOIN app_users u ON u.id = f.followee_id
        WHERE f.follower_id = $1::uuid
          AND ($2::text IS NULL OR (f.created_at, f.followee_id) < ($2::text::timestamptz, $3::uuid))
        ORDER BY f.created_at DESC, f.followee_id DESC
        LIMIT $4
        "#,
    )
    .bind(user_id)
    .bind(cursor_time)
    .bind(cursor_id)
    .bind(limit)
    .fetch_all(db.pool())
    .await?;
    Ok(rows)
}
