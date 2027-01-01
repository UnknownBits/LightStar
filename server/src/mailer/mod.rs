//! 邮件发送抽象层：配置存在数据库里，可在控制台修改；支持 SMTP 与通用 HTTP API
//! （Resend / 阿里云 DirectMail / 腾讯云 SES 等都可用模板适配）。
//!
//! 密钥字段在数据库中以 `v1:<nonce>:<ciphertext>` 形式加密保存，绝不会通过接口返回客户端。
//! 解密密钥来自 `MAIL_SETTINGS_KEY`（32 字节 base64），没有它则无法保存或读取密钥。

use std::time::Duration;

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use chacha20poly1305::{
    aead::{Aead, KeyInit, OsRng},
    XChaCha20Poly1305, XNonce,
};
use lettre::{
    message::header::ContentType, transport::smtp::authentication::Credentials, AsyncSmtpTransport,
    AsyncTransport, Message, Tokio1Executor,
};
use rand::RngCore;

use crate::error::{ApiError, ApiResult};
use crate::models::MailSettingsRow;

/// 对外展示与内部使用的邮件通道类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MailProvider {
    Smtp,
    Api,
}

impl MailProvider {
    pub fn from_db(s: &str) -> Self {
        match s {
            "api" => Self::Api,
            _ => Self::Smtp,
        }
    }
}

/// 解密后的邮件配置，只存在于服务端内存中。
#[derive(Debug, Clone)]
pub struct MailSettings {
    pub provider: MailProvider,
    pub enabled: bool,
    pub from_name: String,
    pub from_email: String,
    pub smtp_host: Option<String>,
    pub smtp_port: Option<i32>,
    pub smtp_tls: String,
    pub smtp_username: Option<String>,
    pub smtp_password: Option<String>,
    pub api_url: Option<String>,
    pub api_key: Option<String>,
    pub api_body_template: Option<String>,
}

impl MailSettings {
    /// 把数据库里的密文列解密成可直接使用的配置。
    pub fn decrypt(row: MailSettingsRow, key: Option<&[u8; 32]>) -> ApiResult<Self> {
        let smtp_password = match row.smtp_password_enc {
            Some(v) => Some(decrypt(&v, key)?),
            None => None,
        };
        let api_key = match row.api_key_enc {
            Some(v) => Some(decrypt(&v, key)?),
            None => None,
        };
        Ok(Self {
            provider: MailProvider::from_db(&row.provider),
            enabled: row.enabled,
            from_name: row.from_name,
            from_email: row.from_email,
            smtp_host: row.smtp_host,
            smtp_port: row.smtp_port,
            smtp_tls: row.smtp_tls,
            smtp_username: row.smtp_username,
            smtp_password,
            api_url: row.api_url,
            api_key,
            api_body_template: row.api_body_template,
        })
    }

    /// 校验当前通道的必填项是否齐全。
    pub fn validate(&self) -> ApiResult<()> {
        if self.from_email.trim().is_empty() || !self.from_email.contains('@') {
            return Err(ApiError::bad_request("发件邮箱无效"));
        }
        match self.provider {
            MailProvider::Smtp => {
                if self.smtp_host.as_deref().unwrap_or("").trim().is_empty() {
                    return Err(ApiError::bad_request("请先配置 SMTP 主机"));
                }
            }
            MailProvider::Api => {
                if self.api_url.as_deref().unwrap_or("").trim().is_empty() {
                    return Err(ApiError::bad_request("请先配置 API 地址"));
                }
            }
        }
        Ok(())
    }
}

/// 加密一个密钥字段。没有密钥时直接报错，避免把明文写进库。
pub fn encrypt(value: &str, key: Option<&[u8; 32]>) -> ApiResult<String> {
    let key = key.ok_or_else(|| {
        ApiError::bad_request("服务器未配置 MAIL_SETTINGS_KEY，无法保存密钥；请先联系管理员")
    })?;
    let cipher = XChaCha20Poly1305::new(key.into());
    let mut nonce_bytes = [0u8; 24];
    OsRng.fill_bytes(&mut nonce_bytes);
    let nonce = XNonce::from_slice(&nonce_bytes);
    let ciphertext = cipher
        .encrypt(nonce, value.as_bytes())
        .map_err(|_| ApiError::internal("密钥加密失败"))?;
    Ok(format!(
        "v1:{}:{}",
        B64.encode(nonce_bytes),
        B64.encode(ciphertext)
    ))
}

fn decrypt(value: &str, key: Option<&[u8; 32]>) -> ApiResult<String> {
    let key = key
        .ok_or_else(|| ApiError::unavailable("服务器未配置 MAIL_SETTINGS_KEY，无法读取邮件密钥"))?;
    let mut parts = value.splitn(3, ':');
    let version = parts.next().unwrap_or("");
    let nonce_b64 = parts.next().unwrap_or("");
    let cipher_b64 = parts.next().unwrap_or("");
    if version != "v1" {
        return Err(ApiError::internal("不支持的密钥密文版本"));
    }
    let nonce_bytes = B64
        .decode(nonce_b64)
        .map_err(|_| ApiError::internal("密钥格式错误"))?;
    let ciphertext = B64
        .decode(cipher_b64)
        .map_err(|_| ApiError::internal("密钥格式错误"))?;
    let nonce = XNonce::from_slice(&nonce_bytes);
    let cipher = XChaCha20Poly1305::new(key.into());
    let plain = cipher
        .decrypt(nonce, ciphertext.as_ref())
        .map_err(|_| ApiError::internal("密钥解密失败，请检查 MAIL_SETTINGS_KEY"))?;
    String::from_utf8(plain).map_err(|_| ApiError::internal("密钥不是合法 UTF-8"))
}

/// 解析 `MAIL_SETTINGS_KEY`（32 字节 base64）。
pub fn parse_mail_settings_key(raw: Option<String>) -> anyhow::Result<Option<[u8; 32]>> {
    let Some(raw) = raw else { return Ok(None) };
    let raw = raw.trim();
    if raw.is_empty() {
        return Ok(None);
    }
    let bytes = B64
        .decode(raw)
        .map_err(|_| anyhow::anyhow!("MAIL_SETTINGS_KEY 不是合法的 base64"))?;
    let arr: [u8; 32] = bytes.try_into().map_err(|v: Vec<u8>| {
        anyhow::anyhow!(
            "MAIL_SETTINGS_KEY 解码后应为 32 字节，实际为 {} 字节",
            v.len()
        )
    })?;
    Ok(Some(arr))
}

/// 发送结果，用于区分「真正发出」与「开发环境只写日志」。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    Sent,
    DevLogged,
}

/// 无状态的邮件发送器。配置从库里读取，因此改配置无需重启。
pub struct Mailer {
    http: reqwest::Client,
    /// 仅用于开发：未启用或无有效配置时把验证码打到日志。
    dev_log: bool,
}

impl Mailer {
    pub fn new() -> Self {
        Self {
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(10))
                .build()
                .unwrap_or_else(|_| reqwest::Client::new()),
            dev_log: cfg!(debug_assertions),
        }
    }

    /// 发送邮箱验证码。返回是否真正投递，供注册接口决定 `verification_sent`。
    pub async fn send_verification(
        &self,
        settings: &MailSettings,
        to: &str,
        code: &str,
    ) -> ApiResult<Delivery> {
        let subject = "LightStar 邮箱验证码";
        let body = format!(
            "你的 LightStar 邮箱验证码是：{code}\n\
             验证码 15 分钟内有效，请勿转发给他人。\n\
             如果你没有进行此操作，请忽略这封邮件。\n\n\
             —— LightStar 社区"
        );
        self.send(settings, to, subject, &body).await
    }

    /// 供控制台「发送测试邮件」使用。
    pub async fn send_test(&self, settings: &MailSettings, to: &str) -> ApiResult<Delivery> {
        self.send(
            settings,
            to,
            "LightStar 邮件配置测试",
            "如果你收到这封邮件，说明当前邮件通道配置正确。\n—— LightStar 社区",
        )
        .await
    }

    async fn send(
        &self,
        settings: &MailSettings,
        to: &str,
        subject: &str,
        body: &str,
    ) -> ApiResult<Delivery> {
        if !settings.enabled {
            return Err(ApiError::unavailable("邮件服务尚未启用，请联系管理员"));
        }
        settings.validate()?;

        match settings.provider {
            MailProvider::Smtp => self.send_smtp(settings, to, subject, body).await,
            MailProvider::Api => self.send_api(settings, to, subject, body).await,
        }
    }

    async fn send_smtp(
        &self,
        settings: &MailSettings,
        to: &str,
        subject: &str,
        body: &str,
    ) -> ApiResult<Delivery> {
        let host = settings.smtp_host.as_deref().unwrap_or("");
        let port = settings.smtp_port.unwrap_or(587) as u16;
        let transport = match settings.smtp_tls.as_str() {
            "implicit" => AsyncSmtpTransport::<Tokio1Executor>::relay(host)
                .map_err(|e| ApiError::internal(format!("SMTP 配置失败：{e}")))?,
            "none" => AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(host),
            _ => AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(host)
                .map_err(|e| ApiError::internal(format!("SMTP 配置失败：{e}")))?,
        };
        let mut transport = transport.port(port).timeout(Some(Duration::from_secs(10)));
        if let Some(user) = settings.smtp_username.as_deref() {
            if !user.is_empty() {
                let pass = settings.smtp_password.as_deref().unwrap_or("");
                transport =
                    transport.credentials(Credentials::new(user.to_string(), pass.to_string()));
            }
        }
        let from = format!("{} <{}>", settings.from_name, settings.from_email);
        let from = from
            .parse()
            .map_err(|_| ApiError::internal("发件人地址格式无效"))?;
        let to = to
            .parse()
            .map_err(|_| ApiError::bad_request("收件邮箱地址无效"))?;
        let email = Message::builder()
            .from(from)
            .to(to)
            .subject(subject)
            .header(ContentType::TEXT_PLAIN)
            .body(body.to_string())
            .map_err(|_| ApiError::internal("构造邮件失败"))?;
        let transport = transport.build();
        transport
            .send(email)
            .await
            .map_err(|e| ApiError::unavailable(format!("邮件发送失败：{e}")))?;
        Ok(Delivery::Sent)
    }

    async fn send_api(
        &self,
        settings: &MailSettings,
        to: &str,
        subject: &str,
        body: &str,
    ) -> ApiResult<Delivery> {
        let url = settings.api_url.as_deref().unwrap_or("");
        let template = settings.api_body_template.as_deref().unwrap_or(
            r#"{"from":"{{from_name}} <{{from}}>","to":["{{to}}"],"subject":"{{subject}}","text":"{{body}}"}"#,
        );
        let mut rendered = template.to_string();
        for (key, value) in [
            ("{{from_name}}", settings.from_name.as_str()),
            ("{{from}}", settings.from_email.as_str()),
            ("{{to}}", to),
            ("{{subject}}", subject),
            ("{{body}}", body),
        ] {
            rendered = rendered.replace(key, &json_escape(value));
        }
        let json_body: serde_json::Value = serde_json::from_str(&rendered)
            .map_err(|e| ApiError::internal(format!("API 请求模板不是合法 JSON：{e}")))?;
        let mut req = self.http.post(url).json(&json_body);
        if let Some(key) = settings.api_key.as_deref() {
            if !key.is_empty() {
                req = req.bearer_auth(key);
            }
        }
        let res = req
            .send()
            .await
            .map_err(|e| ApiError::unavailable(format!("邮件 API 请求失败：{e}")))?;
        if !res.status().is_success() {
            let status = res.status();
            let text = res.text().await.unwrap_or_default();
            tracing::error!(%status, response = %text, "邮件 API 返回错误");
            return Err(ApiError::unavailable("邮件 API 返回错误"));
        }
        Ok(Delivery::Sent)
    }

    /// 开发环境兜底：没有可用通道时把验证码写到日志。
    pub fn dev_log_code(&self, to: &str, code: &str, purpose: &str) -> bool {
        if !self.dev_log {
            return false;
        }
        tracing::warn!(
            to = %mask_email(to),
            code = %code,
            "开发环境邮件未发送，{}验证码如下（仅日志可见）",
            purpose
        );
        true
    }
}

fn json_escape(s: &str) -> String {
    let q = serde_json::to_string(s).unwrap_or_else(|_| "\"\"".to_string());
    if q.len() >= 2 {
        q[1..q.len() - 1].to_string()
    } else {
        String::new()
    }
}

fn mask_email(email: &str) -> String {
    let (name, domain) = match email.split_once('@') {
        Some(v) => v,
        None => return "***".to_string(),
    };
    let head: String = name.chars().take(2).collect();
    format!("{head}***@{domain}")
}
