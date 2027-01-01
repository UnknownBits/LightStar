//! 通行密钥（WebAuthn 凭证）的持久化。

use super::sql;
use crate::db::Db;
use crate::error::ApiResult;
use crate::models::PasskeyRow;

const PASSKEYS: &str = "user_passkeys";

const PASSKEY_COLUMNS: &str = r#"
    id, user_id::text AS user_id, label, public_key, alg, sign_count, transports,
    aaguid::text AS aaguid, backup_eligible, backup_state,
    to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at,
    to_char(last_used_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS last_used_at
"#;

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

/// 写入新凭证；凭证 ID 已存在时不覆盖、返回 `None`（并发注册由主键冲突判定）。
pub async fn insert_passkey(db: &Db, key: NewPasskey<'_>) -> ApiResult<Option<PasskeyRow>> {
    Ok(sqlx::query_as::<_, PasskeyRow>(sql(format!(
        "INSERT INTO {PASSKEYS} \
         (id, user_id, label, public_key, alg, sign_count, transports, \
          aaguid, backup_eligible, backup_state) \
         VALUES ($1, $2::uuid, $3, $4, $5, $6, $7, $8::uuid, $9, $10) \
         ON CONFLICT (id) DO NOTHING \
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
    .fetch_optional(db.pool())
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
