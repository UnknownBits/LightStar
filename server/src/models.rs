use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct UserRow {
    pub id: String,
    pub email: String,
    pub display_name: String,
    #[serde(default)]
    pub password_hash: Option<String>,
    #[serde(default)]
    pub created_at: Option<String>,
    #[serde(default)]
    pub last_login_at: Option<String>,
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
    pub created_at: Option<String>,
    pub has_password: bool,
    pub passkey_count: usize,
}

impl PublicUser {
    pub fn from_row(row: &UserRow, passkey_count: usize) -> Self {
        Self {
            id: row.id.clone(),
            email: row.email.clone(),
            display_name: row.display_name.clone(),
            created_at: row.created_at.clone(),
            has_password: row.password_hash.is_some(),
            passkey_count,
        }
    }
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
