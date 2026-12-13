use serde_json::{json, Value};
use sqlx::FromRow;
use uuid::Uuid;

use crate::db::Db;
use crate::error::ApiResult;
use crate::models::{AccountStatus, MailSettingsRow, NoteRow, PasskeyRow, UserRow};
use crate::permissions::Role;

const USERS: &str = "app_users";
const PASSKEYS: &str = "user_passkeys";
const NOTES: &str = "user_notes";

// 时间列在库里是 timestamptz，读出来统一转成前端使用的 ISO 8601 字符串。
// 用户相关 ID 在库里是 UUID，读出来转成 String 交给 Rust / HTTP 层。
// 写回时用 $n::uuid（与 aaguid 的写法一致），因此 Rust 侧无需引入 sqlx 的 uuid feature。

// 这些 sqlx 0.9 要求 SQL 来源是 &'static str 或被标记为已审计的动态字符串。
// 本文件的 format! 只拼接下方这些内部常量（列名/表名），不含任何外部输入，
// 因此用 sql() 显式声明"已人工审计、无注入风险"。
fn sql(s: String) -> sqlx::AssertSqlSafe<String> {
    sqlx::AssertSqlSafe(s)
}

const USER_COLUMNS: &str = r#"
    id::text AS id, email, display_name, password_hash, status,
    to_char(email_verified_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS email_verified_at,
    to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at,
    to_char(last_login_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS last_login_at
"#;

const PASSKEY_COLUMNS: &str = r#"
    id, user_id::text AS user_id, label, public_key, alg, sign_count, transports,
    aaguid::text AS aaguid, backup_eligible, backup_state,
    to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at,
    to_char(last_used_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS last_used_at
"#;

/// 审计事件名。集中定义，避免各处拼写漂移。
pub const AUDIT_PASSKEY_REGISTERED: &str = "passkey_registered";
pub const AUDIT_PASSKEY_DELETED: &str = "passkey_deleted";
/// 断言返回的计数器没有严格递增；是否阻断登录取决于凭证类型。
pub const AUDIT_PASSKEY_COUNTER_REGRESSION: &str = "passkey_counter_regression";
pub const AUDIT_AUTHORIZATION_UPDATED: &str = "authorization_updated";
pub const AUDIT_AUTHORIZATION_OVERRIDES_CLEARED: &str = "authorization_overrides_cleared";

const NOTE_COLUMNS: &str = r#"
    id, owner_id::text AS owner_id, title, content, pinned,
    to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at,
    to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS updated_at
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

/// 单个请求所需的授权快照：账户状态 + 角色 + 角色授权 + 个人覆盖。
#[derive(Debug, Clone)]
pub struct AuthorizationSnapshot {
    pub status: AccountStatus,
    pub role: Role,
    pub role_permissions: Vec<String>,
    pub allows: Vec<String>,
    pub denies: Vec<String>,
}

/// 一次查询取齐授权判定所需的全部信息（原来要分两次查 status 与 is_admin）。
pub async fn authorization_snapshot(db: &Db, id: &str) -> ApiResult<Option<AuthorizationSnapshot>> {
    #[derive(sqlx::FromRow)]
    struct SnapshotRow {
        status: String,
        role: String,
        role_permissions: Vec<String>,
        allows: Vec<String>,
        denies: Vec<String>,
    }

    let snapshot_sql = r#"
        WITH me AS (
            SELECT u.id,
                   u.status,
                   COALESCE(ur.role, 'user') AS role,
                   COALESCE((SELECT rank FROM roles WHERE name = COALESCE(ur.role, 'user')), 10) AS rank
            FROM app_users u
            LEFT JOIN user_roles ur ON ur.user_id = u.id
            WHERE u.id = $1::uuid
        )
        SELECT
            me.status,
            me.role,
            -- 角色继承：取所有 rank 不高于本角色层级的授权
            COALESCE((
                SELECT array_agg(DISTINCT rp.permission)
                FROM role_permissions rp
                JOIN roles r ON r.name = rp.role
                WHERE r.rank <= me.rank
            ), ARRAY[]::text[]) AS role_permissions,
            COALESCE((
                SELECT array_agg(o.permission)
                FROM user_permission_overrides o
                WHERE o.user_id = me.id AND o.effect = 'allow'
            ), ARRAY[]::text[]) AS allows,
            COALESCE((
                SELECT array_agg(o.permission)
                FROM user_permission_overrides o
                WHERE o.user_id = me.id AND o.effect = 'deny'
            ), ARRAY[]::text[]) AS denies
        FROM me
    "#;

    let row = sqlx::query_as::<_, SnapshotRow>(snapshot_sql)
        .bind(id)
        .fetch_optional(db.pool())
        .await?;

    Ok(row.map(|row| AuthorizationSnapshot {
        status: AccountStatus::from_db(&row.status),
        role: Role::from_db(&row.role),
        role_permissions: row.role_permissions,
        allows: row.allows,
        denies: row.denies,
    }))
}

// ---------------------------------------------------------------- 根账户（super）

/// 启动引导的结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SuperBootstrapOutcome {
    /// 新建了 super 账户，调用方需要打印初始密码
    Created,
    /// 账户已存在，只把它提升为 super
    Promoted,
    /// 系统里已有 super，本次不做任何事
    AlreadyExists,
    /// 未配置 SUPER_EMAIL
    NotConfigured,
    /// 同邮箱账户存在但未激活 / 邮箱未验证
    AccountNotEligible,
}

pub struct SuperBootstrapResult {
    pub outcome: SuperBootstrapOutcome,
}

pub async fn super_user_id(db: &Db) -> ApiResult<Option<String>> {
    Ok(
        sqlx::query_scalar("SELECT user_id::text FROM user_roles WHERE role = 'super' LIMIT 1")
            .fetch_optional(db.pool())
            .await?,
    )
}

/// 幂等的根账户引导：
/// - 已有 super → 不动；
/// - 未配置邮箱 → 不动；
/// - 同邮箱账户已存在 → 只在已激活且邮箱已验证时提升角色，**绝不覆盖密码**；
/// - 账户不存在 → 新建账户并设为 super。
pub async fn ensure_bootstrap_super(
    db: &Db,
    email: Option<&str>,
    password_hash: &str,
) -> ApiResult<SuperBootstrapResult> {
    if super_user_id(db).await?.is_some() {
        return Ok(SuperBootstrapResult {
            outcome: SuperBootstrapOutcome::AlreadyExists,
        });
    }

    let Some(email) = email else {
        return Ok(SuperBootstrapResult {
            outcome: SuperBootstrapOutcome::NotConfigured,
        });
    };

    if let Some(existing) = user_by_email(db, email).await? {
        let eligible = existing.account_status() == AccountStatus::Active
            && existing.email_verified_at.is_some();
        if !eligible {
            return Ok(SuperBootstrapResult {
                outcome: SuperBootstrapOutcome::AccountNotEligible,
            });
        }
        sqlx::query(
            "INSERT INTO user_roles (user_id, role) VALUES ($1::uuid, 'super')
             ON CONFLICT (user_id) DO UPDATE SET role = 'super'",
        )
        .bind(&existing.id)
        .execute(db.pool())
        .await?;
        return Ok(SuperBootstrapResult {
            outcome: SuperBootstrapOutcome::Promoted,
        });
    }

    let display_name = email
        .split('@')
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or("super")
        .chars()
        .take(32)
        .collect::<String>();

    let mut tx = db.pool().begin().await?;
    let user_id = Uuid::new_v4().to_string();
    sqlx::query(
        "INSERT INTO app_users (id, email, display_name, password_hash, status, email_verified_at)
         VALUES ($1::uuid, $2, $3, $4, 'active', now())",
    )
    .bind(&user_id)
    .bind(email)
    .bind(display_name)
    .bind(password_hash)
    .execute(&mut *tx)
    .await?;
    sqlx::query("INSERT INTO user_roles (user_id, role) VALUES ($1::uuid, 'super')")
        .bind(&user_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;

    Ok(SuperBootstrapResult {
        outcome: SuperBootstrapOutcome::Created,
    })
}

/// 重置 super 账户密码；不存在 super 时返回 `None`。
pub async fn reset_super_password(
    db: &Db,
    password_hash: &str,
) -> ApiResult<Option<(String, String)>> {
    let Some(id) = super_user_id(db).await? else {
        return Ok(None);
    };
    let email: String = sqlx::query_scalar(
        "UPDATE app_users SET password_hash = $2 WHERE id = $1::uuid RETURNING email",
    )
    .bind(&id)
    .bind(password_hash)
    .fetch_one(db.pool())
    .await?;
    Ok(Some((id, email)))
}

// ---------------------------------------------------------------- 角色与覆盖

/// 统计拥有管理能力的账户数（admin + super），用于"最后一个管理员"保护。
pub async fn count_administrators(db: &Db) -> ApiResult<i64> {
    Ok(sqlx::query_scalar(
        "SELECT count(*) FROM user_roles ur
         JOIN roles r ON r.name = ur.role
         WHERE r.rank >= 30",
    )
    .fetch_one(db.pool())
    .await?)
}

pub async fn role_exists(db: &Db, role: &str) -> ApiResult<bool> {
    Ok(
        sqlx::query_scalar::<_, bool>("SELECT EXISTS(SELECT 1 FROM roles WHERE name = $1)")
            .bind(role)
            .fetch_one(db.pool())
            .await?,
    )
}

pub async fn permission_exists(db: &Db, permission: &str) -> ApiResult<bool> {
    Ok(sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM permission_catalog WHERE permission = $1)",
    )
    .bind(permission)
    .fetch_one(db.pool())
    .await?)
}

/// 权限目录（按名称排序）。
pub async fn permission_catalog(db: &Db) -> ApiResult<Vec<(String, String)>> {
    Ok(
        sqlx::query_as(
            "SELECT permission, description FROM permission_catalog ORDER BY permission",
        )
        .fetch_all(db.pool())
        .await?,
    )
}

/// 角色清单（按层级排序）。
pub async fn role_catalog(db: &Db) -> ApiResult<Vec<(String, i32)>> {
    Ok(sqlx::query_as("SELECT name, rank FROM roles ORDER BY rank")
        .fetch_all(db.pool())
        .await?)
}

/// 用户当前角色；未分配时返回 `None`（等价于 user）。
pub async fn user_role(db: &Db, user_id: &str) -> ApiResult<Option<String>> {
    Ok(
        sqlx::query_scalar("SELECT role FROM user_roles WHERE user_id = $1::uuid")
            .bind(user_id)
            .fetch_optional(db.pool())
            .await?,
    )
}

/// 用户的个人权限覆盖：(permission, effect)。
pub async fn user_overrides(db: &Db, user_id: &str) -> ApiResult<Vec<(String, String)>> {
    Ok(sqlx::query_as(
        "SELECT permission, effect FROM user_permission_overrides
         WHERE user_id = $1::uuid ORDER BY permission",
    )
    .bind(user_id)
    .fetch_all(db.pool())
    .await?)
}

/// 原子地替换用户的角色与覆盖集合。
///
/// 角色与覆盖必须一起生效：只写一半会让权限处于不可预期的中间态。
pub async fn replace_user_authorization(
    db: &Db,
    user_id: &str,
    role: &str,
    overrides: &[(String, String)],
) -> ApiResult<()> {
    let mut tx = db.pool().begin().await?;

    sqlx::query(
        "INSERT INTO user_roles (user_id, role) VALUES ($1::uuid, $2)
         ON CONFLICT (user_id) DO UPDATE SET role = EXCLUDED.role",
    )
    .bind(user_id)
    .bind(role)
    .execute(&mut *tx)
    .await?;

    sqlx::query("DELETE FROM user_permission_overrides WHERE user_id = $1::uuid")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;

    for (permission, effect) in overrides {
        sqlx::query(
            "INSERT INTO user_permission_overrides (user_id, permission, effect)
             VALUES ($1::uuid, $2, $3)",
        )
        .bind(user_id)
        .bind(permission)
        .bind(effect)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;
    Ok(())
}

/// 清空某个用户的全部个人覆盖，保留角色。
pub async fn clear_user_overrides(db: &Db, user_id: &str) -> ApiResult<u64> {
    let affected = sqlx::query("DELETE FROM user_permission_overrides WHERE user_id = $1::uuid")
        .bind(user_id)
        .execute(db.pool())
        .await?
        .rows_affected();
    Ok(affected)
}

pub async fn touch_login(db: &Db, id: &str) -> ApiResult<()> {
    sqlx::query("UPDATE app_users SET last_login_at = now() WHERE id = $1::uuid")
        .bind(id)
        .execute(db.pool())
        .await?;
    Ok(())
}

// ---------------------------------------------------------------- 邮件通道配置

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
pub async fn mark_email_unverified(db: &Db, user_id: &str) -> ApiResult<()> {
    sqlx::query(
        "UPDATE app_users SET status = 'unverified', email_verified_at = NULL \
         WHERE id = $1::uuid AND status <> 'disabled'",
    )
    .bind(user_id)
    .execute(db.pool())
    .await?;
    Ok(())
}

/// 只在 unverified 状态下激活；管理员禁用的账户不会被验证码重新启用。
pub async fn mark_email_verified(db: &Db, user_id: &str) -> ApiResult<bool> {
    let rows = sqlx::query(
        "UPDATE app_users SET status = 'active', email_verified_at = now() \
         WHERE id = $1::uuid AND status = 'unverified'",
    )
    .bind(user_id)
    .execute(db.pool())
    .await?
    .rows_affected();
    Ok(rows > 0)
}

pub async fn passkeys_for_user(db: &Db, user_id: &str) -> ApiResult<Vec<PasskeyRow>> {
    Ok(sqlx::query_as::<_, PasskeyRow>(sql(format!(
        "SELECT {PASSKEY_COLUMNS} FROM {PASSKEYS} \
         WHERE user_id = $1::uuid ORDER BY created_at ASC, id ASC"
    )))
    .bind(user_id)
    .fetch_all(db.pool())
    .await?)
}

pub async fn passkey_by_id(db: &Db, credential_id: &str) -> ApiResult<Option<PasskeyRow>> {
    Ok(sqlx::query_as::<_, PasskeyRow>(sql(format!(
        "SELECT {PASSKEY_COLUMNS} FROM {PASSKEYS} WHERE id = $1 LIMIT 1"
    )))
    .bind(credential_id)
    .fetch_optional(db.pool())
    .await?)
}

/// 新建通行密钥所需的字段。
pub struct NewPasskey<'a> {
    pub id: &'a str,
    pub user_id: &'a str,
    pub label: &'a str,
    /// COSE_Key 原始字节
    pub public_key: &'a [u8],
    pub alg: i16,
    pub sign_count: i64,
    pub transports: Option<&'a str>,
    /// 认证器型号（UUID 文本）；NULL 表示未提供
    pub aaguid: Option<String>,
    pub backup_eligible: bool,
    pub backup_state: bool,
}

pub async fn insert_passkey(db: &Db, key: NewPasskey<'_>) -> ApiResult<PasskeyRow> {
    Ok(sqlx::query_as::<_, PasskeyRow>(sql(format!(
        "INSERT INTO {PASSKEYS} \
         (id, user_id, label, public_key, alg, sign_count, transports, \
          aaguid, backup_eligible, backup_state) \
         VALUES ($1, $2::uuid, $3, $4, $5, $6, $7, $8::uuid, $9, $10) \
         RETURNING {PASSKEY_COLUMNS}"
    )))
    .bind(key.id)
    .bind(key.user_id)
    .bind(key.label)
    .bind(key.public_key)
    .bind(key.alg)
    .bind(key.sign_count)
    .bind(key.transports)
    .bind(key.aaguid)
    .bind(key.backup_eligible)
    .bind(key.backup_state)
    .fetch_one(db.pool())
    .await?)
}

/// 登录时更新计数器与备份状态；`backup_state` 为 `None` 时保持原值。
///
/// 计数器是单调高水位：`GREATEST` 保证即使收到 0、或并发请求乱序落库，
/// 已存的正计数也不会被覆盖回退，否则后续的克隆检测会永久失效。
pub async fn update_passkey(
    db: &Db,
    id: &str,
    sign_count: i64,
    backup_state: Option<bool>,
) -> ApiResult<()> {
    sqlx::query(
        "UPDATE user_passkeys
         SET sign_count = GREATEST(sign_count, $2),
             backup_state = COALESCE($3, backup_state),
             last_used_at = now()
         WHERE id = $1",
    )
    .bind(id)
    .bind(sign_count)
    .bind(backup_state)
    .execute(db.pool())
    .await?;
    Ok(())
}

pub async fn delete_passkey(db: &Db, id: &str, user_id: &str) -> ApiResult<bool> {
    let deleted: Option<String> = sqlx::query_scalar(
        "DELETE FROM user_passkeys WHERE id = $1 AND user_id = $2::uuid RETURNING id",
    )
    .bind(id)
    .bind(user_id)
    .fetch_optional(db.pool())
    .await?;
    Ok(deleted.is_some())
}

pub async fn count_passkeys(db: &Db, user_id: &str) -> ApiResult<usize> {
    let count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM user_passkeys WHERE user_id = $1::uuid")
            .bind(user_id)
            .fetch_one(db.pool())
            .await?;
    Ok(count as usize)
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
}

/// 按 ID 查询用户公开资料，不存在时返回 `None`。
pub async fn public_profile(db: &Db, user_id: &str) -> ApiResult<Option<PublicProfileRow>> {
    let sql = r#"
        SELECT
            id::text AS id,
            display_name,
            to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at,
            to_char(last_login_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS last_login_at
        FROM app_users
        WHERE id = $1::uuid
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

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    /// 需要真实 PostgreSQL 的集成测试（会建一个临时用户并在结束时删除）：
    /// `LIGHTSTAR_TEST_DATABASE_URL=postgres://... cargo test repo:: -- --nocapture`
    #[tokio::test]
    async fn passkey_binary_storage_and_audit() {
        let Ok(url) = std::env::var("LIGHTSTAR_TEST_DATABASE_URL") else {
            eprintln!("跳过 PostgreSQL 测试：未设置 LIGHTSTAR_TEST_DATABASE_URL");
            return;
        };
        let db = Db::connect(&url).await.expect("连接测试数据库失败");
        db.migrate().await.expect("执行迁移失败");

        // 迁移 0002 的核心承诺：公钥以二进制存储。
        let data_type: String = sqlx::query_scalar(
            "SELECT data_type FROM information_schema.columns
             WHERE table_name = 'user_passkeys' AND column_name = 'public_key'",
        )
        .fetch_one(db.pool())
        .await
        .expect("user_passkeys.public_key 列不存在");
        assert_eq!(data_type, "bytea", "public_key 必须是 BYTEA");

        let email = format!("repo-test-{}@example.com", Uuid::new_v4());
        let user = create_user(&db, &email, "repo-test", None).await.unwrap();

        // 新注册账户默认未验证；历史账户由迁移置为 active。
        assert_eq!(user.status, AccountStatus::Unverified.as_str());
        assert_eq!(
            authorization_snapshot(&db, &user.id)
                .await
                .unwrap()
                .unwrap()
                .status,
            AccountStatus::Unverified
        );
        sqlx::query("UPDATE app_users SET status = 'active' WHERE id = $1::uuid")
            .bind(&user.id)
            .execute(db.pool())
            .await
            .unwrap();
        assert_eq!(
            authorization_snapshot(&db, &user.id)
                .await
                .unwrap()
                .unwrap()
                .status,
            AccountStatus::Active
        );

        // 含 0x00 / 0xff 的字节序列，用来证明 BYTEA 往返无损。
        let cose = vec![0xa1u8, 0x01, 0x02, 0x03, 0xff, 0x00];
        let aaguid = Uuid::new_v4().to_string();
        let credential_id = format!("cred-{}", Uuid::new_v4());
        let row = insert_passkey(
            &db,
            NewPasskey {
                id: &credential_id,
                user_id: &user.id,
                label: "集成测试密钥",
                public_key: &cose,
                alg: -7,
                sign_count: 0,
                transports: Some("usb"),
                aaguid: Some(aaguid.clone()),
                backup_eligible: true,
                backup_state: false,
            },
        )
        .await
        .unwrap();

        assert_eq!(row.public_key, cose, "BYTEA 往返必须无损");
        assert_eq!(row.alg, -7);
        assert_eq!(row.aaguid.as_deref(), Some(aaguid.as_str()));
        assert_eq!(row.backup_eligible, Some(true));
        assert_eq!(row.backup_state, Some(false));

        // 登录时应刷新计数器与备份状态
        update_passkey(&db, &row.id, 3, Some(true)).await.unwrap();
        let reread = passkey_by_id(&db, &row.id).await.unwrap().unwrap();
        assert_eq!(reread.sign_count, 3);
        assert_eq!(reread.backup_state, Some(true));

        // 计数器是单调高水位：0 和更小的值都不能覆盖已存计数。
        update_passkey(&db, &row.id, 0, None).await.unwrap();
        update_passkey(&db, &row.id, 2, None).await.unwrap();
        let reread = passkey_by_id(&db, &row.id).await.unwrap().unwrap();
        assert_eq!(reread.sign_count, 3, "计数器不得回退");
        assert_eq!(reread.backup_state, Some(true), "None 应保持原备份状态");

        // 并发落库乱序时，GREATEST 仍应保留最大值。
        let (first, second) = tokio::join!(
            update_passkey(&db, &row.id, 11, None),
            update_passkey(&db, &row.id, 4, None),
        );
        first.unwrap();
        second.unwrap();
        let reread = passkey_by_id(&db, &row.id).await.unwrap().unwrap();
        assert_eq!(reread.sign_count, 11, "乱序更新必须保留高水位");

        // 审计写入
        audit(
            &db,
            Some(&user.id),
            AUDIT_PASSKEY_REGISTERED,
            Some(&row.id),
            json!({ "label": "集成测试密钥" }),
        )
        .await
        .unwrap();
        let count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM audit_logs WHERE actor_id = $1 AND event = $2",
        )
        .bind(&user.id)
        .bind(AUDIT_PASSKEY_REGISTERED)
        .fetch_one(db.pool())
        .await
        .unwrap();
        assert_eq!(count, 1);

        // 清理：审计表没有外键，需要手动删；用户删除会级联清掉凭证。
        sqlx::query("DELETE FROM audit_logs WHERE actor_id = $1")
            .bind(&user.id)
            .execute(db.pool())
            .await
            .unwrap();
        assert!(delete_user(&db, &user.id).await.unwrap());
        assert!(passkey_by_id(&db, &credential_id).await.unwrap().is_none());
    }
}
