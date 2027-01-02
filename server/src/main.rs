mod api;
mod auth;
mod bootstrap;
mod config;
mod content;
mod content_limit;
mod db;
mod error;
mod flow;
#[cfg(test)]
mod friend_tests;
mod login_limit;
mod mailer;
mod models;
mod passkey;
mod permissions;
#[cfg(test)]
mod post_tests;

mod redis_conn;
mod repo;
mod routes;
mod secret;
mod session;
mod state;

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use crate::db::Db;
use crate::flow::FlowStore;
use crate::login_limit::LoginLimiter;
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

    let settings_key = secret::parse_key(cfg.mail_settings_key.clone())
        .map_err(|err| anyhow::anyhow!("MAIL_SETTINGS_KEY 配置错误：{err}"))?;
    if settings_key.is_none() {
        tracing::warn!("MAIL_SETTINGS_KEY 未配置：无法在控制台保存或读取邮件与第三方登录密钥");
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

    // 登录限流与认证存储共用 Redis；未配置时退回进程内存（单实例开发）。
    let login_limiter = match &redis {
        Some(conn) => LoginLimiter::redis(conn.clone()),
        None => LoginLimiter::memory(),
    };
    tracing::info!(backend = login_limiter.backend_name(), "登录失败限流已就绪");

    // 帖子与评论写入限流与认证存储共用 Redis；未配置时退回进程内存。
    let content_limiter = match &redis {
        Some(conn) => content_limit::ContentLimiter::redis(conn.clone()),
        None => content_limit::ContentLimiter::memory(),
    };
    tracing::info!(
        backend = content_limiter.backend_name(),
        "内容写入限流已就绪"
    );

    let state = AppState {
        db,
        flows: Arc::new(flows),
        sessions: Arc::new(sessions),
        login_limiter,
        content_limiter,
        cookie_secure: cfg.cookie_secure,
        mailer: Some(Arc::new(mailer::Mailer::new())),
        settings_key,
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

    // ConnectInfo 提供 TCP 对端地址，供登录限流在缺少 X-Forwarded-For 时兜底。
    // 优雅退出分两段：收到 Ctrl-C / SIGTERM 前不设总时长上限；收到信号后
    // 最多再等 8 秒让在途请求完成（compose 给 10 秒退出宽限，留 2 秒余量）。
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
    tokio::spawn(async move {
        shutdown_signal().await;
        let _ = shutdown_tx.send(true);
    });

    let server = axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(wait_for_shutdown(shutdown_rx.clone()));

    serve_until_shutdown(server, shutdown_rx, Duration::from_secs(8)).await?;
    Ok(())
}

/// 等待退出信号置位（收到 Ctrl-C / SIGTERM 后调用方发送 `true`）。
async fn wait_for_shutdown(mut rx: tokio::sync::watch::Receiver<bool>) {
    loop {
        if *rx.borrow_and_update() {
            return;
        }
        if rx.changed().await.is_err() {
            // 信号任务异常退出：不再触发退出，避免服务被误停。
            std::future::pending::<()>().await;
        }
    }
}

/// 运行 HTTP 服务直到它自行结束；收到退出信号后最多再等待 `drain_grace` 让在途请求完成。
async fn serve_until_shutdown(
    server: impl std::future::IntoFuture<Output = std::io::Result<()>>,
    shutdown_rx: tokio::sync::watch::Receiver<bool>,
    drain_grace: Duration,
) -> std::io::Result<()> {
    let server = server.into_future();
    tokio::pin!(server);

    let drain_timeout = async move {
        wait_for_shutdown(shutdown_rx).await;
        tokio::time::sleep(drain_grace).await;
    };
    tokio::pin!(drain_timeout);

    tokio::select! {
        result = &mut server => result,
        _ = &mut drain_timeout => {
            tracing::warn!(
                grace_secs = drain_grace.as_secs(),
                "优雅退出超时，仍有在途请求未完成"
            );
            Ok(())
        }
    }
}

/// 等待 Ctrl-C 或 SIGTERM，随后停止接收新连接并等待在途请求完成。
async fn shutdown_signal() {
    let ctrl_c = async {
        match tokio::signal::ctrl_c().await {
            Ok(()) => {}
            Err(err) => {
                tracing::error!(%err, "监听 Ctrl-C 失败");
                std::future::pending::<()>().await;
            }
        }
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(err) => {
                tracing::error!(%err, "监听 SIGTERM 失败");
                std::future::pending::<()>().await;
            }
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }

    tracing::info!("收到退出信号：停止接收新请求，等待在途请求完成");
}

#[cfg(test)]
mod tests {
    use super::{serve_until_shutdown, Duration};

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

    #[tokio::test]
    async fn server_keeps_running_without_shutdown_signal() {
        let (_tx, rx) = tokio::sync::watch::channel(false);
        let server = std::future::pending::<std::io::Result<()>>();
        let result = tokio::time::timeout(
            Duration::from_millis(150),
            serve_until_shutdown(server, rx, Duration::from_millis(30)),
        )
        .await;
        assert!(
            result.is_err(),
            "未收到退出信号时，服务不应因宽限计时提前退出"
        );
    }

    #[tokio::test]
    async fn shutdown_drain_waits_grace_before_timing_out() {
        let (tx, rx) = tokio::sync::watch::channel(false);
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(20)).await;
            let _ = tx.send(true);
        });

        let started = std::time::Instant::now();
        let server = std::future::pending::<std::io::Result<()>>();
        let result = serve_until_shutdown(server, rx, Duration::from_millis(60)).await;
        assert!(result.is_ok());
        assert!(
            started.elapsed() >= Duration::from_millis(60),
            "收到退出信号后应等待在途请求宽限期"
        );
    }

    #[tokio::test]
    async fn server_result_is_returned_before_drain_timeout() {
        let (_tx, rx) = tokio::sync::watch::channel(false);
        let server = async { Ok(()) };
        let result = tokio::time::timeout(
            Duration::from_millis(200),
            serve_until_shutdown(server, rx, Duration::from_secs(8)),
        )
        .await
        .expect("服务自行结束时不应等待宽限期");
        assert!(result.is_ok());
    }
}
