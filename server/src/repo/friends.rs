//! 好友关系数据访问：单表规范化 pair 状态机、黑名单、好友隐私设置。
//!
//! 所有 pair 写操作在事务内先获取 pair 级 advisory lock，再读取状态并迁移；
//! 接受好友时在同一事务内补齐双向关注（user_follows）。

use sqlx::{Postgres, Transaction};

use super::sql;
use crate::db::Db;
use crate::error::{ApiError, ApiResult};

/// 发送侧待处理好友申请上限；收到方、黑名单、好友总数不设硬上限。
pub const PENDING_OUTGOING_LIMIT: i64 = 50;
/// 拒绝后再次申请的冷却时长。
const DECLINE_COOLDOWN_HOURS: i64 = 24;

const REL_COLUMNS: &str = r#"
    r.id::text AS id,
    r.user_a::text AS user_a,
    r.user_b::text AS user_b,
    r.requester_id::text AS requester_id,
    r.addressee_id::text AS addressee_id,
    r.status,
    r.request_message,
    to_char(r.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at,
    to_char(r.updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS updated_at,
    to_char(r.responded_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS responded_at
"#;

const REL_RETURNING: &str = r#"
    id::text AS id,
    user_a::text AS user_a,
    user_b::text AS user_b,
    requester_id::text AS requester_id,
    addressee_id::text AS addressee_id,
    status,
    request_message,
    to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at,
    to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS updated_at,
    to_char(responded_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS responded_at
"#;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct FriendRelationshipRow {
    pub id: String,
    pub user_a: String,
    pub user_b: String,
    pub requester_id: String,
    pub addressee_id: String,
    pub status: String,
    pub request_message: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub responded_at: Option<String>,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct FriendListItemRow {
    pub relationship_id: String,
    pub user_id: String,
    pub display_name: String,
    pub since: Option<String>,
    pub updated_at_exact: String,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct FriendRequestItemRow {
    pub relationship_id: String,
    pub user_id: String,
    pub display_name: String,
    pub message: Option<String>,
    pub created_at: String,
    pub updated_at_exact: String,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct FriendBlockItemRow {
    pub relationship_id: String,
    pub user_id: String,
    pub display_name: String,
    pub blocked_at: String,
    pub updated_at_exact: String,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct FriendSummaryRow {
    pub friends: i64,
    pub incoming: i64,
    pub outgoing: i64,
    pub blocks: i64,
    pub request_policy: String,
}

#[derive(Debug)]
pub enum CreateRequestOutcome {
    Pending(FriendRelationshipRow),
    Accepted(FriendRelationshipRow),
    Cooldown { retry_after: u64 },
}

/// 对一对用户加事务级 pair 锁；所有涉及该 pair 的关注 / 好友写操作共用。
pub(super) async fn lock_pair(
    tx: &mut Transaction<'_, Postgres>,
    first: &str,
    second: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "SELECT pg_advisory_xact_lock(hashtextextended(\
         LEAST($1::uuid, $2::uuid)::text || ':' || GREATEST($1::uuid, $2::uuid)::text, 0))",
    )
    .bind(first)
    .bind(second)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn ensure_mutual_follow(
    tx: &mut Transaction<'_, Postgres>,
    first: &str,
    second: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO user_follows (follower_id, followee_id, created_at) \
         VALUES ($1::uuid, $2::uuid, now()), ($2::uuid, $1::uuid, now()) \
         ON CONFLICT DO NOTHING",
    )
    .bind(first)
    .bind(second)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn remove_mutual_follow(
    tx: &mut Transaction<'_, Postgres>,
    first: &str,
    second: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "DELETE FROM user_follows \
         WHERE (follower_id = $1::uuid AND followee_id = $2::uuid) \
            OR (follower_id = $2::uuid AND followee_id = $1::uuid)",
    )
    .bind(first)
    .bind(second)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn find_by_pair_tx(
    tx: &mut Transaction<'_, Postgres>,
    first: &str,
    second: &str,
    for_update: bool,
) -> Result<Option<FriendRelationshipRow>, sqlx::Error> {
    let lock = if for_update { " FOR UPDATE" } else { "" };
    let query = format!(
        "SELECT {REL_COLUMNS} FROM friend_relationships r \
         WHERE r.user_a = LEAST($1::uuid, $2::uuid) \
           AND r.user_b = GREATEST($1::uuid, $2::uuid){lock}"
    );
    sqlx::query_as::<_, FriendRelationshipRow>(sql(query))
        .bind(first)
        .bind(second)
        .fetch_optional(&mut **tx)
        .await
}

async fn find_by_id_tx(
    tx: &mut Transaction<'_, Postgres>,
    relationship_id: &str,
    for_update: bool,
) -> Result<Option<FriendRelationshipRow>, sqlx::Error> {
    let lock = if for_update { " FOR UPDATE" } else { "" };
    let query = format!(
        "SELECT {REL_COLUMNS} FROM friend_relationships r \
         WHERE r.id = $1::uuid{lock}"
    );
    sqlx::query_as::<_, FriendRelationshipRow>(sql(query))
        .bind(relationship_id)
        .fetch_optional(&mut **tx)
        .await
}

async fn accept_locked(
    tx: &mut Transaction<'_, Postgres>,
    row: &FriendRelationshipRow,
) -> ApiResult<FriendRelationshipRow> {
    let query = format!(
        "UPDATE friend_relationships r \
         SET status = 'accepted', responded_at = now(), updated_at = now(), request_message = NULL \
         WHERE r.id = $1::uuid RETURNING {REL_RETURNING}"
    );
    let updated = sqlx::query_as::<_, FriendRelationshipRow>(sql(query))
        .bind(&row.id)
        .fetch_one(&mut **tx)
        .await?;
    ensure_mutual_follow(tx, &row.requester_id, &row.addressee_id).await?;
    Ok(updated)
}

async fn check_outgoing_limit(tx: &mut Transaction<'_, Postgres>, actor: &str) -> ApiResult<()> {
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM friend_relationships \
         WHERE requester_id = $1::uuid AND status = 'pending'",
    )
    .bind(actor)
    .fetch_one(&mut **tx)
    .await?;
    if count >= PENDING_OUTGOING_LIMIT {
        return Err(ApiError::conflict("待处理的好友申请过多，请先处理或撤回"));
    }
    Ok(())
}

/// 读取两人之间的规范化关系行（不存在返回 None）。
pub async fn relationship_by_pair(
    db: &Db,
    first: &str,
    second: &str,
) -> ApiResult<Option<FriendRelationshipRow>> {
    let query = format!(
        "SELECT {REL_COLUMNS} FROM friend_relationships r \
         WHERE r.user_a = LEAST($1::uuid, $2::uuid) \
           AND r.user_b = GREATEST($1::uuid, $2::uuid)"
    );
    Ok(sqlx::query_as::<_, FriendRelationshipRow>(sql(query))
        .bind(first)
        .bind(second)
        .fetch_optional(db.pool())
        .await?)
}

/// 好友列表（仅 accepted），按 `(updated_at DESC, id DESC)` 游标分页。
pub async fn list_friends(
    db: &Db,
    user_id: &str,
    cursor: Option<(&str, &str)>,
    limit: i64,
) -> ApiResult<Vec<FriendListItemRow>> {
    let cursor_time = cursor.map(|(time, _)| time);
    let cursor_id = cursor.map(|(_, id)| id);
    let rows = sqlx::query_as::<_, FriendListItemRow>(
        r#"
        SELECT
            r.id::text AS relationship_id,
            other.id::text AS user_id,
            other.display_name,
            to_char(r.responded_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS since,
            to_char(r.updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.US"Z"') AS updated_at_exact
        FROM friend_relationships r
        JOIN app_users other
          ON other.id = CASE WHEN r.user_a = $1::uuid THEN r.user_b ELSE r.user_a END
        WHERE (r.user_a = $1::uuid OR r.user_b = $1::uuid)
          AND r.status = 'accepted'
          AND ($2::text IS NULL OR (r.updated_at, r.id) < ($2::text::timestamptz, $3::uuid))
        ORDER BY r.updated_at DESC, r.id DESC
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

/// 待处理申请列表；`incoming = true` 查收到的（addressee = 我），否则查发出的。
pub async fn list_requests(
    db: &Db,
    user_id: &str,
    incoming: bool,
    cursor: Option<(&str, &str)>,
    limit: i64,
) -> ApiResult<Vec<FriendRequestItemRow>> {
    let cursor_time = cursor.map(|(time, _)| time);
    let cursor_id = cursor.map(|(_, id)| id);
    let rows = if incoming {
        sqlx::query_as::<_, FriendRequestItemRow>(
            r#"
            SELECT
                r.id::text AS relationship_id,
                other.id::text AS user_id,
                other.display_name,
                r.request_message AS message,
                to_char(r.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at,
                to_char(r.updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.US"Z"') AS updated_at_exact
            FROM friend_relationships r
            JOIN app_users other ON other.id = r.requester_id
            WHERE r.addressee_id = $1::uuid
              AND r.status = 'pending'
              AND ($2::text IS NULL OR (r.updated_at, r.id) < ($2::text::timestamptz, $3::uuid))
            ORDER BY r.updated_at DESC, r.id DESC
            LIMIT $4
            "#,
        )
        .bind(user_id)
        .bind(cursor_time)
        .bind(cursor_id)
        .bind(limit)
        .fetch_all(db.pool())
        .await?
    } else {
        sqlx::query_as::<_, FriendRequestItemRow>(
            r#"
            SELECT
                r.id::text AS relationship_id,
                other.id::text AS user_id,
                other.display_name,
                r.request_message AS message,
                to_char(r.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at,
                to_char(r.updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.US"Z"') AS updated_at_exact
            FROM friend_relationships r
            JOIN app_users other ON other.id = r.addressee_id
            WHERE r.requester_id = $1::uuid
              AND r.status = 'pending'
              AND ($2::text IS NULL OR (r.updated_at, r.id) < ($2::text::timestamptz, $3::uuid))
            ORDER BY r.updated_at DESC, r.id DESC
            LIMIT $4
            "#,
        )
        .bind(user_id)
        .bind(cursor_time)
        .bind(cursor_id)
        .bind(limit)
        .fetch_all(db.pool())
        .await?
    };
    Ok(rows)
}

/// 我拉黑的人（按 `(updated_at DESC, id DESC)` 游标分页）。
pub async fn list_blocks(
    db: &Db,
    user_id: &str,
    cursor: Option<(&str, &str)>,
    limit: i64,
) -> ApiResult<Vec<FriendBlockItemRow>> {
    let cursor_time = cursor.map(|(time, _)| time);
    let cursor_id = cursor.map(|(_, id)| id);
    let rows = sqlx::query_as::<_, FriendBlockItemRow>(
        r#"
        SELECT
            r.id::text AS relationship_id,
            other.id::text AS user_id,
            other.display_name,
            to_char(r.updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS blocked_at,
            to_char(r.updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.US"Z"') AS updated_at_exact
        FROM friend_relationships r
        JOIN app_users other ON other.id = r.addressee_id
        WHERE r.requester_id = $1::uuid
          AND r.status = 'blocked'
          AND ($2::text IS NULL OR (r.updated_at, r.id) < ($2::text::timestamptz, $3::uuid))
        ORDER BY r.updated_at DESC, r.id DESC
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

/// 汇总计数与隐私策略。
pub async fn summary(db: &Db, user_id: &str) -> ApiResult<FriendSummaryRow> {
    Ok(sqlx::query_as::<_, FriendSummaryRow>(
        r#"
        SELECT
            (SELECT count(*) FROM friend_relationships
              WHERE (user_a = $1::uuid OR user_b = $1::uuid) AND status = 'accepted') AS friends,
            (SELECT count(*) FROM friend_relationships
              WHERE addressee_id = $1::uuid AND status = 'pending') AS incoming,
            (SELECT count(*) FROM friend_relationships
              WHERE requester_id = $1::uuid AND status = 'pending') AS outgoing,
            (SELECT count(*) FROM friend_relationships
              WHERE requester_id = $1::uuid AND status = 'blocked') AS blocks,
            COALESCE((SELECT request_policy FROM friend_settings WHERE user_id = $1::uuid), 'everyone')
                AS request_policy
        "#,
    )
    .bind(user_id)
    .fetch_one(db.pool())
    .await?)
}

/// 读取用户的好友申请隐私策略（缺省 everyone）。
pub async fn request_policy(db: &Db, user_id: &str) -> ApiResult<String> {
    let policy: Option<String> =
        sqlx::query_scalar("SELECT request_policy FROM friend_settings WHERE user_id = $1::uuid")
            .bind(user_id)
            .fetch_optional(db.pool())
            .await?;
    Ok(policy.unwrap_or_else(|| "everyone".to_string()))
}

/// 更新好友申请隐私策略并返回新值。
pub async fn update_request_policy(db: &Db, user_id: &str, policy: &str) -> ApiResult<String> {
    Ok(sqlx::query_scalar(
        "INSERT INTO friend_settings (user_id, request_policy, updated_at) \
         VALUES ($1::uuid, $2, now()) \
         ON CONFLICT (user_id) DO UPDATE \
         SET request_policy = EXCLUDED.request_policy, updated_at = now() \
         RETURNING request_policy",
    )
    .bind(user_id)
    .bind(policy)
    .fetch_one(db.pool())
    .await?)
}

/// 发送好友申请（或幂等 / 自动接受 / 冷却 / 超限）。
pub async fn create_request(
    db: &Db,
    actor: &str,
    target: &str,
    message: Option<&str>,
) -> ApiResult<CreateRequestOutcome> {
    if actor == target {
        return Err(ApiError::bad_request("不能添加自己为好友"));
    }
    let mut tx = db.pool().begin().await?;
    lock_pair(&mut tx, actor, target).await?;

    if let Some(row) = find_by_pair_tx(&mut tx, actor, target, true).await? {
        match row.status.as_str() {
            "blocked" => {
                return Err(ApiError::forbidden("暂时无法向该用户发送好友申请"));
            }
            "accepted" => {
                ensure_mutual_follow(&mut tx, &row.user_a, &row.user_b).await?;
                tx.commit().await?;
                return Ok(CreateRequestOutcome::Accepted(row));
            }
            "pending" => {
                if row.requester_id == actor {
                    tx.commit().await?;
                    return Ok(CreateRequestOutcome::Pending(row));
                }
                let accepted = accept_locked(&mut tx, &row).await?;
                tx.commit().await?;
                return Ok(CreateRequestOutcome::Accepted(accepted));
            }
            "declined" => {
                let cooldown_remaining: i64 = sqlx::query_scalar(
                    "SELECT GREATEST(0, CEIL(EXTRACT(EPOCH FROM \
                     (COALESCE(responded_at, updated_at) + ($2::bigint * interval '1 hour') - now()))))::bigint \
                     FROM friend_relationships WHERE id = $1::uuid",
                )
                .bind(&row.id)
                .bind(DECLINE_COOLDOWN_HOURS)
                .fetch_one(&mut *tx)
                .await?;
                if cooldown_remaining > 0 {
                    tx.commit().await?;
                    return Ok(CreateRequestOutcome::Cooldown {
                        retry_after: cooldown_remaining as u64,
                    });
                }
                check_outgoing_limit(&mut tx, actor).await?;
                let query = format!(
                    "UPDATE friend_relationships r \
                     SET status = 'pending', requester_id = $2::uuid, addressee_id = $3::uuid, \
                         request_message = $4, responded_at = NULL, updated_at = now() \
                     WHERE r.id = $1::uuid RETURNING {REL_RETURNING}"
                );
                let updated = sqlx::query_as::<_, FriendRelationshipRow>(sql(query))
                    .bind(&row.id)
                    .bind(actor)
                    .bind(target)
                    .bind(message)
                    .fetch_one(&mut *tx)
                    .await?;
                tx.commit().await?;
                return Ok(CreateRequestOutcome::Pending(updated));
            }
            _ => {}
        }
    }

    check_outgoing_limit(&mut tx, actor).await?;
    let query = format!(
        "INSERT INTO friend_relationships \
         (user_a, user_b, requester_id, addressee_id, status, request_message, created_at, updated_at) \
         VALUES (LEAST($1::uuid, $2::uuid), GREATEST($1::uuid, $2::uuid), \
                 $1::uuid, $2::uuid, 'pending', $3, now(), now()) \
         RETURNING {REL_RETURNING}"
    );
    let inserted = sqlx::query_as::<_, FriendRelationshipRow>(sql(query))
        .bind(actor)
        .bind(target)
        .bind(message)
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(CreateRequestOutcome::Pending(inserted))
}

/// 接受好友申请；同一事务内补齐双向关注。
pub async fn accept_request(
    db: &Db,
    actor: &str,
    relationship_id: &str,
) -> ApiResult<FriendRelationshipRow> {
    let mut tx = db.pool().begin().await?;
    let Some(initial) = find_by_id_tx(&mut tx, relationship_id, false).await? else {
        return Err(ApiError::not_found("好友申请不存在"));
    };
    lock_pair(&mut tx, &initial.user_a, &initial.user_b).await?;
    let Some(row) = find_by_id_tx(&mut tx, relationship_id, true).await? else {
        return Err(ApiError::not_found("好友申请不存在"));
    };
    if row.addressee_id != actor {
        return Err(ApiError::not_found("好友申请不存在"));
    }
    match row.status.as_str() {
        "accepted" => {
            ensure_mutual_follow(&mut tx, &row.user_a, &row.user_b).await?;
            tx.commit().await?;
            Ok(row)
        }
        "pending" => {
            let accepted = accept_locked(&mut tx, &row).await?;
            tx.commit().await?;
            Ok(accepted)
        }
        _ => Err(ApiError::conflict("该好友申请已失效")),
    }
}

/// 拒绝好友申请（仅 addressee，且必须为 pending）。
pub async fn decline_request(db: &Db, actor: &str, relationship_id: &str) -> ApiResult<()> {
    let mut tx = db.pool().begin().await?;
    let Some(initial) = find_by_id_tx(&mut tx, relationship_id, false).await? else {
        return Err(ApiError::not_found("好友申请不存在"));
    };
    lock_pair(&mut tx, &initial.user_a, &initial.user_b).await?;
    let Some(row) = find_by_id_tx(&mut tx, relationship_id, true).await? else {
        return Err(ApiError::not_found("好友申请不存在"));
    };
    if row.addressee_id != actor {
        return Err(ApiError::not_found("好友申请不存在"));
    }
    if row.status != "pending" {
        return Err(ApiError::conflict("该好友申请已失效"));
    }
    sqlx::query(
        "UPDATE friend_relationships \
         SET status = 'declined', responded_at = now(), updated_at = now(), request_message = NULL \
         WHERE id = $1::uuid",
    )
    .bind(relationship_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// 撤销自己发出的待处理申请（物理删除关系行）。
pub async fn cancel_request(db: &Db, actor: &str, relationship_id: &str) -> ApiResult<()> {
    let mut tx = db.pool().begin().await?;
    let Some(initial) = find_by_id_tx(&mut tx, relationship_id, false).await? else {
        return Err(ApiError::not_found("好友申请不存在"));
    };
    lock_pair(&mut tx, &initial.user_a, &initial.user_b).await?;
    let Some(row) = find_by_id_tx(&mut tx, relationship_id, true).await? else {
        return Err(ApiError::not_found("好友申请不存在"));
    };
    if row.requester_id != actor {
        return Err(ApiError::not_found("好友申请不存在"));
    }
    if row.status != "pending" {
        return Err(ApiError::conflict("该好友申请已失效"));
    }
    sqlx::query("DELETE FROM friend_relationships WHERE id = $1::uuid")
        .bind(relationship_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

/// 删除好友关系（保留双方当前关注关系）。
pub async fn remove_friend(db: &Db, actor: &str, target: &str) -> ApiResult<()> {
    if actor == target {
        return Err(ApiError::bad_request("不能删除自己的好友关系"));
    }
    let mut tx = db.pool().begin().await?;
    lock_pair(&mut tx, actor, target).await?;
    let Some(row) = find_by_pair_tx(&mut tx, actor, target, true).await? else {
        return Err(ApiError::not_found("好友关系不存在"));
    };
    if row.status != "accepted" {
        return Err(ApiError::not_found("好友关系不存在"));
    }
    sqlx::query("DELETE FROM friend_relationships WHERE id = $1::uuid")
        .bind(&row.id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

/// 拉黑：解除好友、删除双向关注、阻止后续关注与好友申请。
///
/// 若已被对方拉黑，保持原拉黑方不变（幂等成功，不泄露拉黑状态）。
pub async fn block_user(db: &Db, actor: &str, target: &str) -> ApiResult<()> {
    if actor == target {
        return Err(ApiError::bad_request("不能拉黑自己"));
    }
    let mut tx = db.pool().begin().await?;
    lock_pair(&mut tx, actor, target).await?;
    let existing = find_by_pair_tx(&mut tx, actor, target, true).await?;
    match existing {
        None => {
            sqlx::query(
                "INSERT INTO friend_relationships \
                 (user_a, user_b, requester_id, addressee_id, status, created_at, updated_at, responded_at) \
                 VALUES (LEAST($1::uuid, $2::uuid), GREATEST($1::uuid, $2::uuid), \
                         $1::uuid, $2::uuid, 'blocked', now(), now(), now())",
            )
            .bind(actor)
            .bind(target)
            .execute(&mut *tx)
            .await?;
        }
        Some(row) => {
            if row.status != "blocked" {
                sqlx::query(
                    "UPDATE friend_relationships \
                     SET status = 'blocked', requester_id = $2::uuid, addressee_id = $3::uuid, \
                         request_message = NULL, responded_at = now(), updated_at = now() \
                     WHERE id = $1::uuid",
                )
                .bind(&row.id)
                .bind(actor)
                .bind(target)
                .execute(&mut *tx)
                .await?;
            }
        }
    }
    remove_mutual_follow(&mut tx, actor, target).await?;
    tx.commit().await?;
    Ok(())
}

/// 解除拉黑：仅原拉黑方本人可解除；删除关系行，不恢复关注 / 好友。
pub async fn unblock_user(db: &Db, actor: &str, target: &str) -> ApiResult<()> {
    if actor == target {
        return Err(ApiError::bad_request("不能解除对自己的拉黑"));
    }
    let mut tx = db.pool().begin().await?;
    lock_pair(&mut tx, actor, target).await?;
    let Some(row) = find_by_pair_tx(&mut tx, actor, target, true).await? else {
        return Err(ApiError::not_found("黑名单记录不存在"));
    };
    if row.status != "blocked" || row.requester_id != actor {
        return Err(ApiError::not_found("黑名单记录不存在"));
    }
    sqlx::query("DELETE FROM friend_relationships WHERE id = $1::uuid")
        .bind(&row.id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}
