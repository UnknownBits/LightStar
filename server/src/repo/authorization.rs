//! 角色、权限与根账户（super）的持久化。

use uuid::Uuid;

use super::user_by_email;
use crate::db::Db;
use crate::error::ApiResult;
use crate::models::AccountStatus;
use crate::permissions::Role;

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
