//! 邮件通道配置与邮箱验证码。

use sqlx::FromRow;

use super::sql;
use crate::db::Db;
use crate::error::ApiResult;
use crate::models::MailSettingsRow;

/// 读取邮件通道配置（单例）。
pub async fn mail_settings(db: &Db) -> ApiResult<MailSettingsRow> {
    Ok(sqlx::query_as::<_, MailSettingsRow>(
        "SELECT provider, enabled, from_name, from_email, smtp_host, smtp_port, smtp_tls, \
         smtp_username, smtp_password_enc, api_url, api_key_enc, api_body_template \
         FROM mail_settings WHERE id = 1",
    )
    .fetch_one(db.pool())
    .await?)
}

pub struct MailSettingsInput<'a> {
    pub provider: &'a str,
    pub enabled: bool,
    pub from_name: &'a str,
    pub from_email: &'a str,
    pub smtp_host: Option<&'a str>,
    pub smtp_port: Option<i32>,
    pub smtp_tls: &'a str,
    pub smtp_username: Option<&'a str>,
    pub smtp_password_enc: Option<&'a str>,
    pub api_url: Option<&'a str>,
    pub api_key_enc: Option<&'a str>,
    pub api_body_template: Option<&'a str>,
    pub updated_by: &'a str,
}

pub async fn update_mail_settings(db: &Db, input: MailSettingsInput<'_>) -> ApiResult<()> {
    sqlx::query(
        "UPDATE mail_settings SET provider = $1, enabled = $2, from_name = $3, from_email = $4, \
         smtp_host = $5, smtp_port = $6, smtp_tls = $7, smtp_username = $8, \
         smtp_password_enc = $9, api_url = $10, api_key_enc = $11, \
         api_body_template = $12, updated_at = now(), updated_by = $13::uuid WHERE id = 1",
    )
    .bind(input.provider)
    .bind(input.enabled)
    .bind(input.from_name)
    .bind(input.from_email)
    .bind(input.smtp_host)
    .bind(input.smtp_port)
    .bind(input.smtp_tls)
    .bind(input.smtp_username)
    .bind(input.smtp_password_enc)
    .bind(input.api_url)
    .bind(input.api_key_enc)
    .bind(input.api_body_template)
    .bind(input.updated_by)
    .execute(db.pool())
    .await?;
    Ok(())
}

// ---------------------------------------------------------------- 邮箱验证码

#[derive(Debug, FromRow)]
pub struct EmailCodeRow {
    pub id: i64,
    pub email: String,
    pub code_hash: String,
    pub attempts: i16,
    pub consumed: bool,
    /// Unix 秒，与 API 层判断保持一致。
    pub expires_unix: i64,
}

const EMAIL_CODE_COLUMNS: &str = r#"
    id, email, code_hash, attempts,
    (consumed_at IS NOT NULL) AS consumed,
    EXTRACT(EPOCH FROM expires_at)::bigint AS expires_unix
"#;

pub async fn email_send_limited(
    db: &Db,
    user_id: &str,
    cooldown_secs: i64,
    max_per_hour: i64,
) -> ApiResult<Option<i64>> {
    let last: Option<i64> = sqlx::query_scalar(
        "SELECT EXTRACT(EPOCH FROM created_at)::bigint FROM email_verifications \
         WHERE user_id = $1::uuid ORDER BY created_at DESC LIMIT 1",
    )
    .bind(user_id)
    .fetch_optional(db.pool())
    .await?;
    if let Some(last) = last {
        let elapsed = now_unix() - last;
        if elapsed < cooldown_secs {
            return Ok(Some(cooldown_secs - elapsed));
        }
    }
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM email_verifications \
         WHERE user_id = $1::uuid AND created_at > now() - interval '1 hour'",
    )
    .bind(user_id)
    .fetch_one(db.pool())
    .await?;
    if count >= max_per_hour {
        return Ok(Some(3600));
    }
    Ok(None)
}

fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub async fn invalidate_email_codes(db: &Db, user_id: &str) -> ApiResult<()> {
    sqlx::query(
        "UPDATE email_verifications SET consumed_at = now() \
         WHERE user_id = $1::uuid AND consumed_at IS NULL",
    )
    .bind(user_id)
    .execute(db.pool())
    .await?;
    Ok(())
}

pub async fn create_email_code(
    db: &Db,
    user_id: &str,
    email: &str,
    code_hash: &str,
    ttl_secs: i64,
) -> ApiResult<()> {
    sqlx::query(
        "INSERT INTO email_verifications (user_id, email, code_hash, expires_at) \
         VALUES ($1::uuid, $2, $3, now() + ($4 * interval '1 second'))",
    )
    .bind(user_id)
    .bind(email)
    .bind(code_hash)
    .bind(ttl_secs)
    .execute(db.pool())
    .await?;
    Ok(())
}

pub async fn latest_email_code(db: &Db, user_id: &str) -> ApiResult<Option<EmailCodeRow>> {
    Ok(sqlx::query_as::<_, EmailCodeRow>(sql(format!(
        "SELECT {EMAIL_CODE_COLUMNS} FROM email_verifications \
         WHERE user_id = $1::uuid ORDER BY created_at DESC, id DESC LIMIT 1"
    )))
    .bind(user_id)
    .fetch_optional(db.pool())
    .await?)
}

pub async fn bump_email_code_attempts(db: &Db, id: i64) -> ApiResult<()> {
    sqlx::query("UPDATE email_verifications SET attempts = attempts + 1 WHERE id = $1")
        .bind(id)
        .execute(db.pool())
        .await?;
    Ok(())
}

pub async fn consume_email_code(db: &Db, id: i64) -> ApiResult<()> {
    sqlx::query("UPDATE email_verifications SET consumed_at = now() WHERE id = $1")
        .bind(id)
        .execute(db.pool())
        .await?;
    Ok(())
}

/// 邮箱变更后回到未验证；管理员禁用的账户保持禁用。
///
/// 与状态更新同事务写入审计上下文，供状态变更触发器记录操作者。
pub async fn mark_email_unverified(
    db: &Db,
    user_id: &str,
    actor_id: Option<&str>,
) -> ApiResult<()> {
    let mut tx = db.pool().begin().await?;
    super::audit::set_audit_context(&mut tx, actor_id, "app").await?;
    sqlx::query(
        "UPDATE app_users SET status = 'unverified', email_verified_at = NULL \
         WHERE id = $1::uuid AND status <> 'disabled'",
    )
    .bind(user_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// 只在 unverified 状态下激活；管理员禁用的账户不会被验证码重新启用。
///
/// 与状态更新同事务写入审计上下文，供状态变更触发器记录操作者。
pub async fn mark_email_verified(
    db: &Db,
    user_id: &str,
    actor_id: Option<&str>,
) -> ApiResult<bool> {
    let mut tx = db.pool().begin().await?;
    super::audit::set_audit_context(&mut tx, actor_id, "app").await?;
    let rows = sqlx::query(
        "UPDATE app_users SET status = 'active', email_verified_at = now() \
         WHERE id = $1::uuid AND status = 'unverified'",
    )
    .bind(user_id)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    tx.commit().await?;
    Ok(rows > 0)
}
