use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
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
    #[serde(default = "default_role")]
    pub role: String,
    #[serde(default)]
    pub token_version: i64,
}

fn default_role() -> String {
    "user".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PasskeyRow {
    pub id: String,
    pub user_id: String,
    pub label: String,
    pub public_key: String,
    pub sign_count: i64,
    #[serde(default)]
    pub transports: Option<String>,
    #[serde(default)]
    pub created_at: Option<String>,
    #[serde(default)]
    pub last_used_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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
    pub role: String,
    pub permissions: Vec<String>,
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
            role: row.role.clone(),
            permissions: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct SessionResponse {
    pub token: String,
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
