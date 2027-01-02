//! 管理端：第三方登录（OAuth）配置接口。
//!
//! 当前仅支持 Microsoft（Entra ID / OIDC）。配置存库，客户端密钥使用
//! `MAIL_SETTINGS_KEY` 加密保存，接口只返回是否已设置，绝不返回明文。
//! 微软登录、绑定与回调流程尚未在此实现。

use std::collections::HashSet;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::common::audit_best_effort;
use crate::auth::AuthUser;
use crate::error::{ApiError, ApiResult};
use crate::models::OAuthProviderSettingsRow;
use crate::permissions;
use crate::repo;
use crate::secret;
use crate::state::AppState;

const PROVIDER_MICROSOFT: &str = "microsoft";
const MICROSOFT_CALLBACK_PATH: &str = "/api/auth/microsoft/callback";
const MAX_REDIRECT_URI_LEN: usize = 512;
const MAX_ALLOWED_TENANTS_LEN: usize = 4096;

#[derive(Debug, Serialize)]
pub struct OAuthProviderSettingsView {
    pub provider: String,
    pub enabled: bool,
    pub client_id: String,
    /// 仅布尔标记，绝不返回明文。
    pub client_secret_set: bool,
    pub tenant: String,
    pub redirect_uri: String,
    pub allowed_tenants: String,
    pub updated_at: Option<String>,
    pub updated_by: Option<String>,
}

impl From<OAuthProviderSettingsRow> for OAuthProviderSettingsView {
    fn from(row: OAuthProviderSettingsRow) -> Self {
        Self {
            provider: row.provider,
            enabled: row.enabled,
            client_id: row.client_id,
            client_secret_set: row.client_secret_enc.is_some(),
            tenant: row.tenant,
            redirect_uri: row.redirect_uri,
            allowed_tenants: row.allowed_tenants,
            updated_at: row.updated_at,
            updated_by: row.updated_by,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct OAuthSettingsResponse {
    pub providers: Vec<OAuthProviderSettingsView>,
}

fn normalize_provider(raw: &str) -> ApiResult<&'static str> {
    match raw.trim() {
        PROVIDER_MICROSOFT => Ok(PROVIDER_MICROSOFT),
        _ => Err(ApiError::new(
            StatusCode::NOT_FOUND,
            "oauth_provider_not_found",
            "未找到该第三方登录配置",
        )),
    }
}

fn normalize_client_id(raw: &str) -> ApiResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    if trimmed.len() > 64 {
        return Err(ApiError::bad_request("客户端 ID 过长"));
    }
    let id = uuid::Uuid::parse_str(trimmed).map_err(|_| {
        ApiError::bad_request("客户端 ID 应为合法的 UUID（Azure 应用的应用程序 ID）")
    })?;
    Ok(id.to_string())
}

fn normalize_tenant(raw: &str) -> ApiResult<String> {
    let value = raw.trim();
    if value.is_empty() {
        return Ok("common".to_string());
    }
    let lower = value.to_ascii_lowercase();
    if matches!(lower.as_str(), "common" | "consumers" | "organizations") {
        return Ok(lower);
    }
    if let Ok(id) = uuid::Uuid::parse_str(value) {
        return Ok(id.to_string());
    }
    Err(ApiError::bad_request(
        "租户只能是 common、consumers、organizations 或合法的租户 ID",
    ))
}

fn normalize_allowed_tenants(raw: &str) -> ApiResult<String> {
    let value = raw.trim();
    if value.is_empty() {
        return Ok(String::new());
    }
    if value.len() > MAX_ALLOWED_TENANTS_LEN {
        return Err(ApiError::bad_request("允许租户列表过长"));
    }
    let mut seen = HashSet::new();
    let mut normalized = Vec::new();
    for part in value.split(|c: char| c == ',' || c.is_whitespace()) {
        if part.is_empty() {
            continue;
        }
        let id = uuid::Uuid::parse_str(part)
            .map_err(|_| ApiError::bad_request("允许租户列表只能包含逗号分隔的租户 ID（UUID）"))?
            .to_string();
        if seen.insert(id.clone()) {
            normalized.push(id);
        }
    }
    Ok(normalized.join(","))
}

fn normalize_redirect_uri(raw: &str) -> ApiResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    if trimmed.len() > MAX_REDIRECT_URI_LEN {
        return Err(ApiError::bad_request("回调地址过长"));
    }
    let url = url::Url::parse(trimmed)
        .map_err(|_| ApiError::bad_request("回调地址必须是合法的绝对 URL"))?;
    if !url.username().is_empty() || url.password().is_some() {
        return Err(ApiError::bad_request("回调地址不能包含用户名或密码"));
    }
    if url.fragment().is_some() {
        return Err(ApiError::bad_request("回调地址不能包含 # 片段"));
    }
    if url.query().is_some() {
        return Err(ApiError::bad_request("回调地址不能包含查询参数"));
    }
    match url.scheme() {
        "https" => {}
        "http" => {
            let host = url.host_str().unwrap_or("");
            if !matches!(host, "localhost" | "127.0.0.1" | "::1" | "[::1]") {
                return Err(ApiError::bad_request(
                    "回调地址除本地 localhost / 127.0.0.1 外必须使用 HTTPS",
                ));
            }
        }
        _ => {
            return Err(ApiError::bad_request(
                "回调地址必须以 https:// 或 http:// 开头",
            ))
        }
    }
    if url.path() != MICROSOFT_CALLBACK_PATH {
        return Err(ApiError::bad_request(format!(
            "回调地址路径必须是 {MICROSOFT_CALLBACK_PATH}"
        )));
    }
    if url.host_str().is_none() {
        return Err(ApiError::bad_request("回调地址缺少主机名"));
    }
    Ok(url.to_string())
}

fn ensure_tenant_consistency(tenant: &str, allowed_tenants: &str) -> ApiResult<()> {
    if uuid::Uuid::parse_str(tenant).is_ok()
        && !allowed_tenants.is_empty()
        && allowed_tenants != tenant
    {
        return Err(ApiError::bad_request(
            "指定租户 ID 时，允许租户列表必须为空或与租户 ID 一致",
        ));
    }
    Ok(())
}

fn ensure_complete_when_enabled(
    enabled: bool,
    client_id: &str,
    client_secret_set: bool,
    redirect_uri: &str,
) -> ApiResult<()> {
    if !enabled {
        return Ok(());
    }
    if client_id.is_empty() {
        return Err(ApiError::bad_request("启用第三方登录前请填写客户端 ID"));
    }
    if !client_secret_set {
        return Err(ApiError::bad_request("启用第三方登录前请填写客户端密钥"));
    }
    if redirect_uri.is_empty() {
        return Err(ApiError::bad_request("启用第三方登录前请填写回调地址"));
    }
    Ok(())
}

/// 读取全部第三方登录配置。
pub async fn get_oauth_settings(
    State(state): State<AppState>,
    user: AuthUser,
) -> ApiResult<Json<OAuthSettingsResponse>> {
    user.require(permissions::OAUTH_SETTINGS_READ)?;
    let rows = repo::list_oauth_provider_settings(&state.db).await?;
    Ok(Json(OAuthSettingsResponse {
        providers: rows.into_iter().map(Into::into).collect(),
    }))
}

#[derive(Debug, Deserialize, Default)]
pub struct OAuthProviderSettingsUpdate {
    pub enabled: Option<bool>,
    pub client_id: Option<String>,
    /// 省略 / null 表示保持不变；空字符串表示清除；非空表示替换。
    pub client_secret: Option<String>,
    pub tenant: Option<String>,
    pub redirect_uri: Option<String>,
    pub allowed_tenants: Option<String>,
}

/// 更新指定 provider 的配置；密钥不会出现在响应或审计详情中。
pub async fn update_oauth_settings(
    State(state): State<AppState>,
    user: AuthUser,
    Path(provider): Path<String>,
    Json(req): Json<OAuthProviderSettingsUpdate>,
) -> ApiResult<Json<OAuthProviderSettingsView>> {
    user.require(permissions::OAUTH_SETTINGS_WRITE)?;
    let provider = normalize_provider(&provider)?;
    let current = repo::oauth_provider_setting(&state.db, provider)
        .await?
        .ok_or_else(|| ApiError::not_found("未找到该第三方登录配置"))?;

    let enabled = req.enabled.unwrap_or(current.enabled);
    let client_id = match req.client_id.as_deref() {
        Some(value) => normalize_client_id(value)?,
        None => current.client_id.clone(),
    };
    let tenant = match req.tenant.as_deref() {
        Some(value) => normalize_tenant(value)?,
        None => current.tenant.clone(),
    };
    let redirect_uri = match req.redirect_uri.as_deref() {
        Some(value) => normalize_redirect_uri(value)?,
        None => current.redirect_uri.clone(),
    };
    let allowed_tenants = match req.allowed_tenants.as_deref() {
        Some(value) => normalize_allowed_tenants(value)?,
        None => current.allowed_tenants.clone(),
    };
    ensure_tenant_consistency(&tenant, &allowed_tenants)?;

    let (client_secret_enc, secret_changed) = match req.client_secret.as_deref().map(str::trim) {
        None => (current.client_secret_enc.clone(), false),
        Some("") => (None, current.client_secret_enc.is_some()),
        Some(value) => (
            Some(secret::encrypt(value, state.settings_key.as_ref())?),
            true,
        ),
    };
    ensure_complete_when_enabled(
        enabled,
        &client_id,
        client_secret_enc.is_some(),
        &redirect_uri,
    )?;

    let mut changed = Vec::new();
    if enabled != current.enabled {
        changed.push("enabled");
    }
    if client_id != current.client_id {
        changed.push("client_id");
    }
    if secret_changed {
        changed.push("client_secret");
    }
    if tenant != current.tenant {
        changed.push("tenant");
    }
    if redirect_uri != current.redirect_uri {
        changed.push("redirect_uri");
    }
    if allowed_tenants != current.allowed_tenants {
        changed.push("allowed_tenants");
    }

    let updated = repo::update_oauth_provider_settings(
        &state.db,
        provider,
        repo::OAuthProviderSettingsInput {
            enabled,
            client_id: &client_id,
            client_secret_enc: client_secret_enc.as_deref(),
            tenant: &tenant,
            redirect_uri: &redirect_uri,
            allowed_tenants: &allowed_tenants,
            updated_by: &user.id,
        },
    )
    .await?;
    if !updated {
        return Err(ApiError::not_found("未找到该第三方登录配置"));
    }

    let row = repo::oauth_provider_setting(&state.db, provider)
        .await?
        .ok_or_else(|| ApiError::internal("读取更新后的第三方登录配置失败"))?;

    audit_best_effort(
        &state,
        &user.id,
        repo::AUDIT_OAUTH_SETTINGS_UPDATED,
        provider,
        json!({
            "provider": provider,
            "enabled": row.enabled,
            "client_id": row.client_id,
            "client_secret_set": row.client_secret_enc.is_some(),
            "client_secret_changed": secret_changed,
            "tenant": row.tenant,
            "redirect_uri": row.redirect_uri,
            "allowed_tenants": row.allowed_tenants,
            "changed": changed,
        }),
    )
    .await;

    Ok(Json(row.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TENANT_A: &str = "11111111-2222-3333-4444-555555555555";
    const TENANT_B: &str = "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee";

    #[test]
    fn normalizes_client_id_and_rejects_non_uuid() {
        assert_eq!(normalize_client_id("  ").unwrap(), "");
        assert_eq!(
            normalize_client_id("  AAAAAAAA-BBBB-CCCC-DDDD-EEEEEEEEEEEE  ").unwrap(),
            TENANT_B
        );
        assert!(normalize_client_id("not-a-uuid").is_err());
        assert!(normalize_client_id(&"a".repeat(65)).is_err());
    }

    #[test]
    fn normalizes_tenant_choices_and_whitelist() {
        assert_eq!(normalize_tenant("").unwrap(), "common");
        assert_eq!(normalize_tenant(" Common ").unwrap(), "common");
        assert_eq!(normalize_tenant("CONSUMERS").unwrap(), "consumers");
        assert_eq!(normalize_tenant("organizations").unwrap(), "organizations");
        assert_eq!(normalize_tenant(TENANT_A).unwrap(), TENANT_A);
        assert!(normalize_tenant("tenant-x").is_err());

        assert_eq!(normalize_allowed_tenants("").unwrap(), "");
        assert_eq!(
            normalize_allowed_tenants(&format!(" {TENANT_A}, {TENANT_B} {TENANT_A}\n")).unwrap(),
            format!("{TENANT_A},{TENANT_B}")
        );
        assert!(normalize_allowed_tenants("not-a-uuid").is_err());
    }

    #[test]
    fn enforces_specific_tenant_whitelist_consistency() {
        assert!(ensure_tenant_consistency(TENANT_A, "").is_ok());
        assert!(ensure_tenant_consistency(TENANT_A, TENANT_A).is_ok());
        assert!(ensure_tenant_consistency(TENANT_A, TENANT_B).is_err());
        assert!(ensure_tenant_consistency("common", TENANT_A).is_ok());
    }

    #[test]
    fn validates_redirect_uri() {
        assert_eq!(
            normalize_redirect_uri("https://example.com/api/auth/microsoft/callback").unwrap(),
            "https://example.com/api/auth/microsoft/callback"
        );
        assert_eq!(
            normalize_redirect_uri("http://localhost:5173/api/auth/microsoft/callback").unwrap(),
            "http://localhost:5173/api/auth/microsoft/callback"
        );
        assert_eq!(
            normalize_redirect_uri("http://127.0.0.1:8080/api/auth/microsoft/callback").unwrap(),
            "http://127.0.0.1:8080/api/auth/microsoft/callback"
        );
        assert!(normalize_redirect_uri("http://example.com/api/auth/microsoft/callback").is_err());
        assert!(normalize_redirect_uri("https://example.com/callback").is_err());
        assert!(
            normalize_redirect_uri("https://example.com/api/auth/microsoft/callback?x=1").is_err()
        );
        assert!(
            normalize_redirect_uri("https://example.com/api/auth/microsoft/callback#x").is_err()
        );
        assert!(normalize_redirect_uri(
            "https://user:pass@example.com/api/auth/microsoft/callback"
        )
        .is_err());
        assert!(normalize_redirect_uri("javascript:alert(1)").is_err());
    }

    #[test]
    fn requires_complete_settings_when_enabled() {
        assert!(ensure_complete_when_enabled(false, "", false, "").is_ok());
        assert!(ensure_complete_when_enabled(true, TENANT_A, true, "https://x").is_ok());
        assert!(ensure_complete_when_enabled(true, "", true, "https://x").is_err());
        assert!(ensure_complete_when_enabled(true, TENANT_A, false, "https://x").is_err());
        assert!(ensure_complete_when_enabled(true, TENANT_A, true, "").is_err());
    }
}
