//! 邮箱验证码发送/校验，以及管理员的邮件通道配置接口。

use axum::extract::State;
use axum::Json;
use rand::Rng;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::common::normalize_email_shared;
use crate::auth::{self, AuthUser};
use crate::error::{ApiError, ApiResult};
use crate::mailer::{self, MailSettings, Mailer};
use crate::permissions;
use crate::repo;
use crate::state::AppState;

/// 验证码有效期与频率限制。
const CODE_TTL_SECS: i64 = 15 * 60;
const RESEND_COOLDOWN_SECS: i64 = 60;
const MAX_SENDS_PER_HOUR: i64 = 5;
const MAX_VERIFY_ATTEMPTS: i16 = 5;

fn generate_code() -> String {
    let n: u32 = rand::thread_rng().gen_range(0..1_000_000);
    format!("{n:06}")
}

/// 写库并发送验证码；注册流程与账户页共用。
pub(super) async fn issue_code(
    state: &AppState,
    mailer: &Mailer,
    user: &crate::models::UserRow,
    code: &str,
) -> ApiResult<mailer::Delivery> {
    let hash = auth::hash_password(code)?;
    repo::invalidate_email_codes(&state.db, &user.id).await?;
    repo::create_email_code(&state.db, &user.id, &user.email, &hash, CODE_TTL_SECS).await?;

    let settings = load_settings_async(state).await?;
    match mailer.send_verification(&settings, &user.email, code).await {
        Ok(d) => Ok(d),
        Err(err) => {
            if mailer.dev_log_code(&user.email, code, "邮箱验证") {
                Ok(mailer::Delivery::DevLogged)
            } else {
                Err(err)
            }
        }
    }
}

async fn load_settings_async(state: &AppState) -> ApiResult<MailSettings> {
    let row = repo::mail_settings(&state.db).await?;
    MailSettings::decrypt(row, state.mail_settings_key.as_ref())
}

/// 发送验证码（当前已登录用户）。新注册账户登录后即可在账户页触发。
pub async fn send_code(State(state): State<AppState>, user: AuthUser) -> ApiResult<Json<Value>> {
    let me = repo::user_by_id(&state.db, &user.id)
        .await?
        .ok_or_else(|| ApiError::unauthorized("账户不存在"))?;
    if me.status == "disabled" {
        return Err(crate::auth::disabled_account_error());
    }
    if me.status == "active" {
        return Err(ApiError::bad_request("该邮箱已验证"));
    }

    let limited = repo::email_send_limited(
        &state.db,
        &user.id,
        RESEND_COOLDOWN_SECS,
        MAX_SENDS_PER_HOUR,
    )
    .await?;
    if let Some(retry_after) = limited {
        return Err(ApiError::too_many_requests(format!(
            "发送过于频繁，请 {retry_after} 秒后再试"
        )));
    }

    let code = generate_code();
    let mailer = state
        .mailer
        .as_ref()
        .ok_or_else(|| ApiError::unavailable("服务器未配置邮件发送能力"))?;
    let delivery = issue_code(&state, mailer, &me, &code).await?;

    // 把枚举转成可序列化的简单标记，避免引入额外序列化依赖。
    let delivered = if delivery == mailer::Delivery::Sent {
        "sent"
    } else {
        "dev_logged"
    };
    Ok(Json(
        json!({ "ok": true, "delivered": delivered, "retry_after": RESEND_COOLDOWN_SECS }),
    ))
}

#[derive(Deserialize)]
pub struct VerifyRequest {
    pub code: String,
}

/// 校验验证码；成功则把 unverified 账户置为 active。
/// 管理员手工禁用的账户不会被这里重新启用。
pub async fn verify_code(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<VerifyRequest>,
) -> ApiResult<Json<Value>> {
    let me = repo::user_by_id(&state.db, &user.id)
        .await?
        .ok_or_else(|| ApiError::unauthorized("账户不存在"))?;
    if me.status == "disabled" {
        return Err(crate::auth::disabled_account_error());
    }
    if me.status == "active" {
        return Err(ApiError::bad_request("该邮箱已验证"));
    }

    let code = req.code.trim();
    if code.len() != 6 || !code.bytes().all(|b| b.is_ascii_digit()) {
        return Err(ApiError::bad_request("请输入 6 位数字验证码"));
    }

    let Some(record) = repo::latest_email_code(&state.db, &user.id).await? else {
        return Err(ApiError::bad_request("验证码不存在，请先发送验证码"));
    };
    if record.consumed || record.expires_unix <= chrono_like_now() {
        return Err(ApiError::bad_request("验证码已过期，请重新发送"));
    }
    if record.email != me.email {
        return Err(ApiError::bad_request("验证码与当前邮箱不匹配，请重新发送"));
    }
    if record.attempts >= MAX_VERIFY_ATTEMPTS {
        repo::consume_email_code(&state.db, record.id).await?;
        return Err(ApiError::too_many_requests(
            "验证码尝试次数过多，请重新发送",
        ));
    }
    if !auth::verify_password(&record.code_hash, code) {
        repo::bump_email_code_attempts(&state.db, record.id).await?;
        return Err(ApiError::bad_request("验证码不正确"));
    }

    repo::consume_email_code(&state.db, record.id).await?;
    repo::mark_email_verified(&state.db, &user.id, Some(&user.id)).await?;
    if let Err(err) = repo::audit(
        &state.db,
        Some(&user.id),
        repo::AUDIT_EMAIL_VERIFIED,
        Some(&user.id),
        json!({ "email": me.email }),
    )
    .await
    {
        tracing::error!(error = %err.message, user = %user.id, "写入邮箱验证审计失败");
    }

    let fresh = repo::user_by_id(&state.db, &user.id)
        .await?
        .ok_or_else(|| ApiError::internal("读取更新后的用户失败"))?;
    Ok(Json(
        json!({ "ok": true, "user": super::common::public_user(&state, &fresh).await? }),
    ))
}

/// 用系统时间（秒）做过期判断，与数据库 now() 对齐。
fn chrono_like_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

// ---------------------------------------------------------------- 管理端：邮件通道配置

#[derive(Serialize)]
pub struct MailSettingsView {
    pub provider: String,
    pub enabled: bool,
    pub from_name: String,
    pub from_email: String,
    pub smtp_host: Option<String>,
    pub smtp_port: Option<i32>,
    pub smtp_tls: String,
    pub smtp_username: Option<String>,
    /// 仅布尔标记，绝不返回明文。
    pub smtp_password_set: bool,
    pub api_url: Option<String>,
    pub api_key_set: bool,
    pub api_body_template: Option<String>,
}

impl From<MailSettingsRow> for MailSettingsView {
    fn from(r: MailSettingsRow) -> Self {
        Self {
            provider: r.provider,
            enabled: r.enabled,
            from_name: r.from_name,
            from_email: r.from_email,
            smtp_host: r.smtp_host,
            smtp_port: r.smtp_port,
            smtp_tls: r.smtp_tls,
            smtp_username: r.smtp_username,
            smtp_password_set: r.smtp_password_enc.is_some(),
            api_url: r.api_url,
            api_key_set: r.api_key_enc.is_some(),
            api_body_template: r.api_body_template,
        }
    }
}

use crate::models::MailSettingsRow;

pub async fn get_mail_settings(
    State(state): State<AppState>,
    user: AuthUser,
) -> ApiResult<Json<MailSettingsView>> {
    user.require(permissions::MAIL_SETTINGS_READ)?;
    let row = repo::mail_settings(&state.db).await?;
    Ok(Json(row.into()))
}

#[derive(Deserialize, Default)]
pub struct MailSettingsUpdate {
    pub provider: Option<String>,
    pub enabled: Option<bool>,
    pub from_name: Option<String>,
    pub from_email: Option<String>,
    pub smtp_host: Option<String>,
    pub smtp_port: Option<i32>,
    pub smtp_tls: Option<String>,
    pub smtp_username: Option<String>,
    /// 只有非空才覆盖；传空字符串表示清除已保存的密钥。
    pub smtp_password: Option<String>,
    pub api_url: Option<String>,
    pub api_key: Option<String>,
    pub api_body_template: Option<String>,
}

pub async fn update_mail_settings(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<MailSettingsUpdate>,
) -> ApiResult<Json<MailSettingsView>> {
    user.require(permissions::MAIL_SETTINGS_WRITE)?;
    let current = repo::mail_settings(&state.db).await?;

    let provider = match req.provider.as_deref() {
        Some("api") => "api".to_string(),
        Some("smtp") | None => "smtp".to_string(),
        Some(_) => return Err(ApiError::bad_request("provider 只能是 smtp 或 api")),
    };
    let smtp_tls = req.smtp_tls.unwrap_or(current.smtp_tls);
    if !matches!(smtp_tls.as_str(), "starttls" | "implicit" | "none") {
        return Err(ApiError::bad_request(
            "smtp_tls 只能是 starttls / implicit / none",
        ));
    }
    let from_name = req.from_name.unwrap_or(current.from_name);
    let from_email =
        normalize_email_shared(req.from_email.as_deref().unwrap_or(&current.from_email))?;

    let smtp_password_enc = match req.smtp_password {
        Some(v) if v.is_empty() => None,
        Some(v) => Some(mailer::encrypt(&v, state.mail_settings_key.as_ref())?),
        None => current.smtp_password_enc,
    };
    let api_key_enc = match req.api_key {
        Some(v) if v.is_empty() => None,
        Some(v) => Some(mailer::encrypt(&v, state.mail_settings_key.as_ref())?),
        None => current.api_key_enc,
    };

    repo::update_mail_settings(
        &state.db,
        repo::MailSettingsInput {
            provider: &provider,
            enabled: req.enabled.unwrap_or(current.enabled),
            from_name: &from_name,
            from_email: &from_email,
            smtp_host: req.smtp_host.as_deref().or(current.smtp_host.as_deref()),
            smtp_port: req.smtp_port.or(current.smtp_port),
            smtp_tls: &smtp_tls,
            smtp_username: req
                .smtp_username
                .as_deref()
                .or(current.smtp_username.as_deref()),
            smtp_password_enc: smtp_password_enc.as_deref(),
            api_url: req.api_url.as_deref().or(current.api_url.as_deref()),
            api_key_enc: api_key_enc.as_deref(),
            api_body_template: req
                .api_body_template
                .as_deref()
                .or(current.api_body_template.as_deref()),
            updated_by: &user.id,
        },
    )
    .await?;

    let row = repo::mail_settings(&state.db).await?;
    Ok(Json(row.into()))
}

#[derive(Deserialize)]
pub struct TestMailRequest {
    pub to: String,
}

pub async fn send_test_mail(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<TestMailRequest>,
) -> ApiResult<Json<Value>> {
    user.require(permissions::MAIL_TEST)?;
    let to = normalize_email_shared(&req.to)?;
    let settings = load_settings_async(&state).await?;
    settings.validate()?;
    let mailer = state
        .mailer
        .as_ref()
        .ok_or_else(|| ApiError::unavailable("服务器未配置邮件发送能力"))?;
    let delivery = match mailer.send_test(&settings, &to).await {
        Ok(d) => d,
        Err(err) => {
            if mailer.dev_log_code(&to, "------", "测试") {
                mailer::Delivery::DevLogged
            } else {
                return Err(err);
            }
        }
    };
    let delivered = if delivery == mailer::Delivery::Sent {
        "sent"
    } else {
        "dev_logged"
    };
    Ok(Json(json!({ "ok": true, "delivered": delivered })))
}
