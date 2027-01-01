//! 启动配置：只从环境变量读取，缺省值偏向本地开发安全。

use std::path::PathBuf;

use url::Url;

pub struct Config {
    pub host: String,
    pub port: u16,
    pub database_url: String,
    pub rp_id: String,
    pub rp_origin: Url,
    pub rp_name: String,
    pub extra_origins: Vec<Url>,
    pub cookie_secure: bool,
    pub dist_dir: PathBuf,
    pub redis_url: Option<String>,
    pub mail_settings_key: Option<String>,
    /// 首次启动时用于创建根账户的邮箱；已有 super 时忽略。
    pub super_email: Option<String>,
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        let database_url = std::env::var("DATABASE_URL")
            .map_err(|_| anyhow::anyhow!("缺少环境变量 DATABASE_URL（PostgreSQL 连接串）"))?;

        let rp_id = std::env::var("RP_ID").unwrap_or_else(|_| "localhost".to_string());
        let rp_origin = std::env::var("RP_ORIGIN")
            .unwrap_or_else(|_| "http://localhost:5173".to_string())
            .parse::<Url>()?;
        let extra_origins: Vec<Url> = std::env::var("EXTRA_ORIGINS")
            .unwrap_or_default()
            .split(',')
            .filter(|s| !s.trim().is_empty())
            .filter_map(|s| s.trim().parse::<Url>().ok())
            .collect();

        Ok(Self {
            // 默认只绑本机；局域网访问时设 HOST=0.0.0.0。
            host: std::env::var("HOST").unwrap_or_else(|_| "127.0.0.1".to_string()),
            port: std::env::var("PORT")
                .ok()
                .and_then(|p| p.parse().ok())
                .unwrap_or(8080),
            database_url,
            rp_id,
            rp_origin,
            rp_name: std::env::var("RP_NAME").unwrap_or_else(|_| "LightStar 社区".to_string()),
            extra_origins,
            cookie_secure: std::env::var("COOKIE_SECURE")
                .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
                .unwrap_or(false),
            dist_dir: std::env::var("DIST_DIR")
                .map(PathBuf::from)
                .unwrap_or_else(|_| PathBuf::from("../front/dist")),
            redis_url: std::env::var("REDIS_URL")
                .ok()
                .map(|url| url.trim().to_string())
                .filter(|url| !url.is_empty()),
            mail_settings_key: std::env::var("MAIL_SETTINGS_KEY").ok(),
            super_email: std::env::var("SUPER_EMAIL")
                .ok()
                .map(|v| v.trim().to_lowercase())
                .filter(|v| !v.is_empty()),
        })
    }
}
