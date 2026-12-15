mod api;
mod auth;
mod bootstrap;
mod config;
mod db;
mod error;
mod flow;
mod mailer;
mod models;
mod passkey;
mod permissions;
mod redis_conn;
mod repo;
mod routes;
mod session;
mod state;

use std::net::SocketAddr;
use std::sync::Arc;

use crate::db::Db;
use crate::flow::FlowStore;
use crate::session::SessionStore;
use crate::state::AppState;
use config::Config;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // 先加载 .env，让其中的 RUST_LOG 等变量也能生效；错误留到日志初始化后再报。
    let dotenv_result = dotenvy::dotenv();

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,tower_http=warn".into()),
        )
        .init();

    match dotenv_result {
        Ok(_) => {}
        Err(dotenvy::Error::LineParse(_, index)) => tracing::warn!(
            index,
            "server/.env 解析失败：值中包含空格时必须加引号（例如 KEY=\"a b\"），该行之后的配置不会生效"
        ),
        Err(err) => tracing::warn!(%err, "加载 server/.env 失败"),
    }

    // 运维子命令：不启动 HTTP 服务。
    if let Some(command) = std::env::args().nth(1) {
        match command.as_str() {
            "reset-password" => return bootstrap::reset_super_password_command().await,
            other => {
                anyhow::bail!("未知命令：{other}\n可用命令：reset-password（重置 super 账户密码）")
            }
        }
    }

    let cfg = Config::from_env()?;

    // 数据库连接失败直接拒绝启动，避免带着坏配置对外服务。
    let db = Db::connect(&cfg.database_url)
        .await
        .map_err(|err| anyhow::anyhow!("连接 PostgreSQL 失败（DATABASE_URL）：{err}"))?;
    db.migrate()
        .await
        .map_err(|err| anyhow::anyhow!("执行数据库迁移失败：{err}"))?;
    tracing::info!("PostgreSQL 已连接，表结构已就绪");

    bootstrap::ensure_super(&db, cfg.super_email.as_deref()).await?;

    let mail_settings_key = mailer::parse_mail_settings_key(cfg.mail_settings_key.clone())
        .map_err(|err| anyhow::anyhow!("MAIL_SETTINGS_KEY 配置错误：{err}"))?;
    if mail_settings_key.is_none() {
        tracing::warn!("MAIL_SETTINGS_KEY 未配置：无法在控制台保存或读取邮件密钥");
    }

    let mut allowed_origins = vec![cfg.rp_origin.as_str().trim_end_matches('/').to_string()];
    for origin in &cfg.extra_origins {
        allowed_origins.push(origin.as_str().trim_end_matches('/').to_string());
    }

    if !cfg.cookie_secure {
        tracing::warn!("COOKIE_SECURE 未开启：生产环境请设为 true，否则会话 Cookie 会走明文 HTTP");
    }

    // 会话与 WebAuthn 挑战共用一条 Redis 连接；任一存储都不可用时拒绝启动，
    // 避免静默退回内存后多实例行为不一致。
    let redis = match cfg.redis_url.as_deref() {
        Some(url) => Some(
            redis_conn::connect(url)
                .await
                .map_err(|err| anyhow::anyhow!("连接 Redis 失败（REDIS_URL）：{err}"))?,
        ),
        None => None,
    };

    let (sessions, flows) = match &redis {
        Some(conn) => (
            SessionStore::redis(conn.clone()),
            FlowStore::redis(conn.clone()),
        ),
        None => {
            tracing::warn!(
                "未配置 REDIS_URL，会话与 WebAuthn 挑战存储在进程内存：仅适合单实例开发，重启会清空登录态"
            );
            (SessionStore::new(), FlowStore::new())
        }
    };
    tracing::info!(
        session_backend = sessions.backend_name(),
        flow_backend = flows.backend_name(),
        "认证存储已就绪（redis = 多实例共享、重启不掉线）"
    );

    let state = AppState {
        db,
        flows: Arc::new(flows),
        sessions: Arc::new(sessions),
        cookie_secure: cfg.cookie_secure,
        mailer: Some(Arc::new(mailer::Mailer::new())),
        mail_settings_key,
        rp_id: cfg.rp_id.clone(),
        rp_name: cfg.rp_name.clone(),
        allowed_origins,
    };

    tracing::info!(origins = ?state.allowed_origins, "允许的来源（CORS 与写请求来源校验共用）");

    let app = routes::build(state, cfg.dist_dir.clone());

    let host = cfg
        .host
        .parse::<std::net::IpAddr>()
        .map_err(|e| anyhow::anyhow!("HOST 不是合法 IP 地址（{}）：{e}", cfg.host))?;
    let addr = SocketAddr::from((host, cfg.port));
    let listener = tokio::net::TcpListener::bind(addr).await?;

    tracing::info!("服务已启动 http://{addr}");
    tracing::info!(rp_id = %cfg.rp_id, rp_origin = %cfg.rp_origin, "WebAuthn 依赖方配置");

    axum::serve(listener, app).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    /// `.env.example` 必须能被 dotenvy 解析：含空格的值要加引号，
    /// 否则真实 `.env` 会从该行开始静默截断（例如 RP_NAME）。
    #[test]
    fn env_example_parses() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(".env.example");
        let entries = dotenvy::from_path_iter(&path)
            .expect("读取 .env.example 失败")
            .collect::<Result<Vec<_>, _>>()
            .expect(".env.example 语法错误：含空格的值必须加引号");
        assert!(
            entries.iter().any(|(key, _)| key == "DATABASE_URL"),
            "示例配置应包含 DATABASE_URL"
        );
    }
}
