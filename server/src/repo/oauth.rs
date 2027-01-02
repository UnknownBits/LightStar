//! 第三方登录（OAuth）配置与后续身份数据访问。

use super::sql;
use crate::db::Db;
use crate::error::ApiResult;
use crate::models::OAuthProviderSettingsRow;

const OAUTH_COLUMNS: &str = r#"
    provider,
    enabled,
    client_id,
    client_secret_enc,
    tenant,
    redirect_uri,
    allowed_tenants,
    to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS updated_at,
    updated_by::text AS updated_by
"#;

/// 读取全部第三方登录配置（当前仅 microsoft 一行）。
pub async fn list_oauth_provider_settings(db: &Db) -> ApiResult<Vec<OAuthProviderSettingsRow>> {
    Ok(sqlx::query_as::<_, OAuthProviderSettingsRow>(sql(format!(
        "SELECT {OAUTH_COLUMNS} FROM oauth_provider_settings ORDER BY provider ASC"
    )))
    .fetch_all(db.pool())
    .await?)
}

/// 按 provider 读取单条配置。
pub async fn oauth_provider_setting(
    db: &Db,
    provider: &str,
) -> ApiResult<Option<OAuthProviderSettingsRow>> {
    Ok(sqlx::query_as::<_, OAuthProviderSettingsRow>(sql(format!(
        "SELECT {OAUTH_COLUMNS} FROM oauth_provider_settings WHERE provider = $1 LIMIT 1"
    )))
    .bind(provider)
    .fetch_optional(db.pool())
    .await?)
}

pub struct OAuthProviderSettingsInput<'a> {
    pub enabled: bool,
    pub client_id: &'a str,
    pub client_secret_enc: Option<&'a str>,
    pub tenant: &'a str,
    pub redirect_uri: &'a str,
    pub allowed_tenants: &'a str,
    pub updated_by: &'a str,
}

/// 更新指定 provider 的配置；返回是否更新到记录。
pub async fn update_oauth_provider_settings(
    db: &Db,
    provider: &str,
    input: OAuthProviderSettingsInput<'_>,
) -> ApiResult<bool> {
    let rows = sqlx::query(
        "UPDATE oauth_provider_settings SET enabled = $2, client_id = $3, \
         client_secret_enc = $4, tenant = $5, redirect_uri = $6, allowed_tenants = $7, \
         updated_at = now(), updated_by = $8::uuid WHERE provider = $1",
    )
    .bind(provider)
    .bind(input.enabled)
    .bind(input.client_id)
    .bind(input.client_secret_enc)
    .bind(input.tenant)
    .bind(input.redirect_uri)
    .bind(input.allowed_tenants)
    .bind(input.updated_by)
    .execute(db.pool())
    .await?
    .rows_affected();
    Ok(rows > 0)
}
