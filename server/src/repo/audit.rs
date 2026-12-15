//! 安全审计日志。

use serde_json::Value;

use crate::db::Db;
use crate::error::ApiResult;

/// 审计事件名。集中定义，避免各处拼写漂移。
pub const AUDIT_PASSKEY_REGISTERED: &str = "passkey_registered";
pub const AUDIT_PASSKEY_DELETED: &str = "passkey_deleted";
/// 断言返回的计数器没有严格递增；是否阻断登录取决于凭证类型。
pub const AUDIT_PASSKEY_COUNTER_REGRESSION: &str = "passkey_counter_regression";
pub const AUDIT_AUTHORIZATION_UPDATED: &str = "authorization_updated";
pub const AUDIT_AUTHORIZATION_OVERRIDES_CLEARED: &str = "authorization_overrides_cleared";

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
