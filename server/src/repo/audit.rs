//! 安全审计日志。

use serde_json::Value;
use sqlx::{Postgres, Transaction};

use crate::db::Db;
use crate::error::ApiResult;

/// 审计事件名。集中定义，避免各处拼写漂移。
pub const AUDIT_PASSKEY_REGISTERED: &str = "passkey_registered";
pub const AUDIT_PASSKEY_DELETED: &str = "passkey_deleted";
/// 断言返回的计数器没有严格递增；是否阻断登录取决于凭证类型。
pub const AUDIT_PASSKEY_COUNTER_REGRESSION: &str = "passkey_counter_regression";
pub const AUDIT_AUTHORIZATION_UPDATED: &str = "authorization_updated";
pub const AUDIT_AUTHORIZATION_OVERRIDES_CLEARED: &str = "authorization_overrides_cleared";
pub const AUDIT_EMAIL_VERIFIED: &str = "email_verified";
pub const AUDIT_EMAIL_CHANGED: &str = "email_changed";
/// 版主对帖子执行实际生效的管理动作（置顶、精华、锁定、隐藏、恢复）。
pub const AUDIT_POST_MODERATED: &str = "post_moderated";
/// 帖子被作者或版主删除（详情含 `by: author|moderator`）。
pub const AUDIT_POST_DELETED: &str = "post_deleted";
/// 版主对评论执行隐藏、恢复或删除。
pub const AUDIT_POST_COMMENT_MODERATED: &str = "post_comment_moderated";
/// 管理端创建或修改帖子板块。
pub const AUDIT_POST_CATEGORY_MANAGED: &str = "post_category_managed";
/// 管理端修改第三方登录（OAuth）配置；详情不含客户端密钥。
pub const AUDIT_OAUTH_SETTINGS_UPDATED: &str = "oauth_settings_updated";
/// 由 `0005_account_status_audit.sql` 的触发器写入；当前仅测试与前端按事件名引用。
#[allow(dead_code)]
pub const AUDIT_ACCOUNT_STATUS_CHANGED: &str = "account_status_changed";

/// 在当前事务内设置状态变更触发器要读取的审计上下文。
///
/// `set_config(..., is_local = true)` 只作用于当前事务，事务结束自动失效；
/// 因此更新与上下文必须走同一个事务/连接。
pub(super) async fn set_audit_context(
    tx: &mut Transaction<'_, Postgres>,
    actor_id: Option<&str>,
    source: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "SELECT set_config('lightstar.actor_id', $1, true), \
                set_config('lightstar.audit_source', $2, true)",
    )
    .bind(actor_id.unwrap_or(""))
    .bind(source)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// 追加一条安全审计记录。
///
/// 审计是旁路能力：它失败不应该让已经成功的业务操作回滚。因此这里把
/// `Result` 交给调用点，由调用点决定是「记日志继续」还是「整体失败」。
pub async fn audit(
    db: &Db,
    actor_id: Option<&str>,
    event: &str,
    target_id: Option<&str>,
    detail: Value,
) -> ApiResult<()> {
    sqlx::query(
        "INSERT INTO audit_logs (actor_id, event, target_id, detail)
         VALUES ($1, $2, $3, $4)",
    )
    .bind(actor_id)
    .bind(event)
    .bind(target_id)
    .bind(detail)
    .execute(db.pool())
    .await?;
    Ok(())
}

/// 审计日志查询行。`created_at` 统一转为 UTC ISO 8601 字符串。
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct AuditLogRow {
    pub id: i64,
    pub created_at: String,
    pub actor_id: Option<String>,
    pub event: String,
    pub target_id: Option<String>,
    pub detail: Value,
}

/// 按 `(event, user_id)` 筛选审计日志，按 `id DESC` 游标分页。
///
/// `user_id` 同时匹配 `actor_id` 与 `target_id`，因此既能查某个操作者做过什么，
/// 也能查某个用户作为目标的事件（如账户状态变更）。`before_id` 为上一页最后一条的 id。
pub async fn list_audit_logs(
    db: &Db,
    event: Option<&str>,
    user_id: Option<&str>,
    before_id: Option<i64>,
    limit: i64,
) -> ApiResult<Vec<AuditLogRow>> {
    Ok(sqlx::query_as::<_, AuditLogRow>(
        r#"
        SELECT
            id,
            to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at,
            actor_id,
            event,
            target_id,
            detail
        FROM audit_logs
        WHERE ($1::text IS NULL OR event = $1::text)
          AND ($2::text IS NULL OR actor_id = $2::text OR target_id = $2::text)
          AND ($3::bigint IS NULL OR id < $3::bigint)
        ORDER BY id DESC
        LIMIT $4
        "#,
    )
    .bind(event)
    .bind(user_id)
    .bind(before_id)
    .bind(limit)
    .fetch_all(db.pool())
    .await?)
}
