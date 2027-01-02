use serde::{Deserialize, Serialize};

use crate::permissions::Role;

/// 账户状态。数据库里存小写文本，Rust 侧集中转换，避免各处比较裸字符串。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AccountStatus {
    Active,
    Disabled,
    Unverified,
}

impl AccountStatus {
    pub fn from_db(value: &str) -> Self {
        match value {
            "active" => Self::Active,
            "unverified" => Self::Unverified,
            // 未知值按禁用处理：宁可拒绝，也不要把脏数据当成可用账户。
            _ => Self::Disabled,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Disabled => "disabled",
            Self::Unverified => "unverified",
        }
    }

    pub fn is_disabled(self) -> bool {
        matches!(self, Self::Disabled)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct UserRow {
    pub id: String,
    pub email: String,
    pub display_name: String,
    #[serde(default)]
    pub password_hash: Option<String>,
    /// 数据库文本值；对外用 `account_status()` 转成枚举。
    pub status: String,
    #[serde(default)]
    pub email_verified_at: Option<String>,
    #[serde(default)]
    pub created_at: Option<String>,
    #[serde(default)]
    pub last_login_at: Option<String>,
}

impl UserRow {
    pub fn account_status(&self) -> AccountStatus {
        AccountStatus::from_db(&self.status)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct PasskeyRow {
    pub id: String,
    pub user_id: String,
    pub label: String,
    /// COSE_Key 原始 CBOR 字节（库里是 BYTEA）
    pub public_key: Vec<u8>,
    /// COSE 算法标识：-7 = ES256，-257 = RS256
    pub alg: i16,
    pub sign_count: i64,
    #[serde(default)]
    pub transports: Option<String>,
    /// 认证器型号；NULL 表示认证器未提供（全零 AAGUID）
    #[serde(default)]
    pub aaguid: Option<String>,
    /// 凭证是否允许备份（可同步到云端）
    #[serde(default)]
    pub backup_eligible: Option<bool>,
    /// 凭证当前是否已备份
    #[serde(default)]
    pub backup_state: Option<bool>,
    #[serde(default)]
    pub created_at: Option<String>,
    #[serde(default)]
    pub last_used_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct NoteRow {
    pub id: i64,
    pub owner_id: String,
    pub title: String,
    pub content: String,
    pub pinned: bool,
    #[serde(default)]
    pub created_at: Option<String>,
    #[serde(default)]
    pub updated_at: Option<String>,
}

/// 对外暴露的用户信息（绝不包含任何密文）。
#[derive(Debug, Clone, Serialize)]
pub struct PublicUser {
    pub id: String,
    pub email: String,
    pub display_name: String,
    pub status: AccountStatus,
    /// 账户角色；权限由角色层级继承而来。
    pub role: Role,
    /// 服务端算出的最终有效权限，前端只用于显隐，不作为判定依据。
    pub permissions: Vec<String>,
    #[serde(default)]
    pub email_verified_at: Option<String>,
    pub created_at: Option<String>,
    pub has_password: bool,
    pub passkey_count: usize,
}

impl PublicUser {
    /// `role` / `permissions` 由调用方从授权快照算出后传入，避免这里再查一次库。
    pub fn from_row(
        row: &UserRow,
        passkey_count: usize,
        role: Role,
        permissions: Vec<String>,
    ) -> Self {
        Self {
            id: row.id.clone(),
            email: row.email.clone(),
            display_name: row.display_name.clone(),
            status: row.account_status(),
            role,
            permissions,
            email_verified_at: row.email_verified_at.clone(),
            created_at: row.created_at.clone(),
            has_password: row.password_hash.is_some(),
            passkey_count,
        }
    }
}

/// 邮件通道配置（含密文列），仅服务端可见；对外用 `MailSettingsView` 脱敏。
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct MailSettingsRow {
    pub provider: String,
    pub enabled: bool,
    pub from_name: String,
    pub from_email: String,
    pub smtp_host: Option<String>,
    pub smtp_port: Option<i32>,
    pub smtp_tls: String,
    pub smtp_username: Option<String>,
    pub smtp_password_enc: Option<String>,
    pub api_url: Option<String>,
    pub api_key_enc: Option<String>,
    pub api_body_template: Option<String>,
}

/// 第三方登录（OAuth）配置（含密文列），仅服务端可见；对外用 `OAuthProviderSettingsView` 脱敏。
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct OAuthProviderSettingsRow {
    pub provider: String,
    pub enabled: bool,
    pub client_id: String,
    pub client_secret_enc: Option<String>,
    pub tenant: String,
    pub redirect_uri: String,
    pub allowed_tenants: String,
    pub updated_at: Option<String>,
    pub updated_by: Option<String>,
}

/// 登录/注册成功后的响应。凭证只存在于 HttpOnly Cookie 中，不在此返回。
#[derive(Debug, Clone, Serialize)]
pub struct SessionResponse {
    pub user: PublicUser,
}

#[derive(Debug, Clone, Serialize)]
pub struct PasskeyView {
    pub id: String,
    pub label: String,
    pub created_at: Option<String>,
    pub last_used_at: Option<String>,
    pub sign_count: i64,
}

impl From<&PasskeyRow> for PasskeyView {
    fn from(row: &PasskeyRow) -> Self {
        Self {
            id: row.id.clone(),
            label: row.label.clone(),
            created_at: row.created_at.clone(),
            last_used_at: row.last_used_at.clone(),
            sign_count: row.sign_count,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_status_parsing_fails_closed() {
        assert_eq!(AccountStatus::from_db("active"), AccountStatus::Active);
        assert_eq!(
            AccountStatus::from_db("unverified"),
            AccountStatus::Unverified
        );
        assert_eq!(AccountStatus::from_db("disabled"), AccountStatus::Disabled);
        // 数据库约束应挡住脏值；万一绕过，也按禁用处理。
        assert_eq!(AccountStatus::from_db("unknown"), AccountStatus::Disabled);
        assert!(AccountStatus::Disabled.is_disabled());
        assert!(!AccountStatus::Unverified.is_disabled());
    }
}
