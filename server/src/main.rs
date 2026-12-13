mod api;
mod auth;
mod db;
mod error;
mod flow;
mod mailer;
mod models;
mod passkey;
mod permissions;
mod redis_conn;
mod repo;
mod session;
mod state;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::{header, HeaderValue, Method, StatusCode};
use axum::middleware::Next;
use axum::response::Response;
use axum::routing::{delete, get, patch, post};
use axum::Router;
use tower_http::cors::{AllowOrigin, CorsLayer};
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::TraceLayer;
use url::Url;

use crate::db::Db;
use crate::error::ApiError;
use crate::flow::FlowStore;
use crate::session::SessionStore;
use crate::state::AppState;

struct Config {
    host: String,
    port: u16,
    database_url: String,
    rp_id: String,
    rp_origin: Url,
    rp_name: String,
    extra_origins: Vec<Url>,
    cookie_secure: bool,
    dist_dir: PathBuf,
    redis_url: Option<String>,
    mail_settings_key: Option<String>,
    /// 首次启动时用于创建根账户的邮箱；已有 super 时忽略。
    super_email: Option<String>,
}

impl Config {
    fn from_env() -> anyhow::Result<Self> {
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

/// `lightstar-server reset-password`：重置 super 账户密码并退出。
///
/// 只认 super，不接受任何参数：一旦允许指定邮箱，它就变成了
/// "任意账户改密后门"，而这条命令只需要存在于服务器本机上。
async fn reset_super_password_command() -> anyhow::Result<()> {
    let database_url = std::env::var("DATABASE_URL")
        .map_err(|_| anyhow::anyhow!("缺少环境变量 DATABASE_URL（PostgreSQL 连接串）"))?;
    let db = Db::connect(&database_url)
        .await
        .map_err(|err| anyhow::anyhow!("连接 PostgreSQL 失败（DATABASE_URL）：{err}"))?;

    let password = auth::generate_password();
    let hash = auth::hash_password(&password).map_err(|err| anyhow::anyhow!(err.message))?;

    match repo::reset_super_password(&db, &hash)
        .await
        .map_err(|err| anyhow::anyhow!(err.message))?
    {
        Some((id, email)) => {
            // 重置密码属于安全事件：吊销该账户全部会话，逼使用新密码重新登录。
            if let Some(url) = std::env::var("REDIS_URL")
                .ok()
                .filter(|v| !v.trim().is_empty())
            {
                match redis_conn::connect(&url).await {
                    Ok(conn) => {
                        let sessions = SessionStore::redis(conn);
                        match sessions.revoke_user(&id).await {
                            Ok(count) => tracing::info!(revoked = count, "已吊销 super 的全部会话"),
                            Err(err) => tracing::error!(%err.message, "吊销会话失败"),
                        }
                    }
                    Err(err) => tracing::warn!(%err, "连接 Redis 失败，未吊销既有会话"),
                }
            } else {
                tracing::warn!("未配置 REDIS_URL，会话在进程内存中；重启服务后旧会话自然失效");
            }

            println!("=== super 账户密码已重置 ===");
            println!("邮箱：{email}");
            println!("新密码：{password}");
            println!("该密码只显示这一次。");
            Ok(())
        }
        None => anyhow::bail!("系统中不存在 super 账户，无法重置"),
    }
}

/// 写请求的来源校验，作为 `SameSite=Lax` 之外的第二道防线。
///
/// 规则是「带了 Origin 就必须合法」而不是「必须带 Origin」：
/// 跨站表单提交一定会带 Origin（会被拒绝），而某些浏览器对同源请求
/// 不发 Origin，强行要求反而会误伤登录。GET/HEAD/OPTIONS 不改状态，放行。
async fn csrf_guard(
    State(state): State<AppState>,
    req: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let safe = matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS);
    if !safe {
        if let Some(origin) = req.headers().get(header::ORIGIN) {
            let origin = origin.to_str().unwrap_or_default();
            let allowed = state
                .allowed_origins
                .iter()
                .any(|candidate| candidate.eq_ignore_ascii_case(origin));
            if !allowed {
                return Err(ApiError::new(
                    StatusCode::FORBIDDEN,
                    "csrf_rejected",
                    "请求来源校验失败",
                ));
            }
        }
    }
    Ok(next.run(req).await)
}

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
            "reset-password" => return reset_super_password_command().await,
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

    // 根账户引导：只在系统还没有 super 时创建一次。
    let super_exists = repo::super_user_id(&db)
        .await
        .map_err(|err| anyhow::anyhow!(err.message))?
        .is_some();
    if super_exists {
        tracing::info!("super 账户已存在，跳过根账户引导");
    } else {
        match cfg.super_email.as_deref() {
            None => {
                tracing::warn!("未配置 SUPER_EMAIL：系统没有 super 账户，权限管理接口将无人可用")
            }
            Some(email) => {
                // 只有真的要创建时才做一次 Argon2（约百毫秒级开销）。
                let password = auth::generate_password();
                let hash =
                    auth::hash_password(&password).map_err(|err| anyhow::anyhow!(err.message))?;
                let outcome = repo::ensure_bootstrap_super(&db, Some(email), &hash)
                    .await
                    .map_err(|err| anyhow::anyhow!(err.message))?;
                match outcome.outcome {
                    repo::SuperBootstrapOutcome::Created => {
                        println!("=== LightStar 初始根账户 ===");
                        println!("邮箱：{email}");
                        println!("初始密码：{password}");
                        println!("请立即保存；该密码只显示这一次。");
                        println!("忘记后可在服务器执行 `lightstar-server reset-password` 重置。");
                        tracing::warn!(%email, "已创建 super 账户，初始密码已打印到标准输出");
                    }
                    repo::SuperBootstrapOutcome::Promoted => {
                        tracing::info!(%email, "已将现有账户提升为 super（密码保持不变）");
                    }
                    repo::SuperBootstrapOutcome::AlreadyExists => {
                        tracing::info!("super 账户已存在，跳过创建");
                    }
                    repo::SuperBootstrapOutcome::NotConfigured => {
                        tracing::warn!("未配置 SUPER_EMAIL，未创建 super 账户");
                    }
                    repo::SuperBootstrapOutcome::AccountNotEligible => tracing::warn!(
                        %email,
                        "该账户未激活或邮箱未验证，未提升为 super"
                    ),
                }
            }
        }
    }

    let mail_settings_key = mailer::parse_mail_settings_key(cfg.mail_settings_key.clone())
        .map_err(|err| anyhow::anyhow!("MAIL_SETTINGS_KEY 配置错误：{err}"))?;
    if mail_settings_key.is_none() {
        tracing::warn!("MAIL_SETTINGS_KEY 未配置：无法在控制台保存或读取邮件密钥");
    }

    let mut allowed_origins = vec![cfg.rp_origin.as_str().trim_end_matches('/').to_string()];
    for origin in &cfg.extra_origins {
        allowed_origins.push(origin.as_str().trim_end_matches('/').to_string());
    }

    let mut allowed_headers: Vec<HeaderValue> = Vec::new();
    for origin in &allowed_origins {
        if let Ok(v) = origin.parse::<HeaderValue>() {
            allowed_headers.push(v);
        }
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
        mailer: Some(std::sync::Arc::new(mailer::Mailer::new())),
        mail_settings_key,
        rp_id: cfg.rp_id.clone(),
        rp_name: cfg.rp_name.clone(),
        allowed_origins,
    };

    let cors = CorsLayer::new()
        .allow_origin(AllowOrigin::list(allowed_headers))
        .allow_credentials(true)
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([header::AUTHORIZATION, header::CONTENT_TYPE]);

    tracing::info!(origins = ?state.allowed_origins, "允许的来源（CORS 与写请求来源校验共用）");

    let api = Router::new()
        .route("/health", get(api::health))
        .route("/auth/register", post(api::register))
        .route("/auth/login", post(api::login))
        .route("/auth/email/send", post(api::send_code))
        .route("/auth/email/verify", post(api::verify_code))
        .route("/auth/logout", post(api::logout))
        .route(
            "/auth/me",
            get(api::me).patch(api::update_me).delete(api::delete_me),
        )
        .route("/auth/sessions", get(api::list_sessions))
        .route("/auth/sessions/{id}", delete(api::revoke_session))
        .route(
            "/passkeys/register/begin",
            post(api::passkey_register_begin),
        )
        .route(
            "/passkeys/register/finish",
            post(api::passkey_register_finish),
        )
        .route("/passkeys/login/begin", post(api::passkey_login_begin))
        .route("/passkeys/login/finish", post(api::passkey_login_finish))
        .route("/passkeys", get(api::list_passkeys))
        .route("/passkeys/{id}", delete(api::delete_passkey))
        .route("/notes", get(api::list_notes).post(api::create_note))
        .route(
            "/notes/{id}",
            patch(api::update_note).delete(api::delete_note),
        )
        .route("/stats", get(api::stats))
        .route("/users", get(api::list_users))
        .route("/users/{uid}", get(api::user_profile))
        .route("/permissions", get(api::permission_catalog))
        .route(
            "/permissions/{uid}",
            get(api::get_user_authorization)
                .put(api::set_user_authorization)
                .delete(api::clear_user_authorization),
        )
        .route(
            "/admin/mail",
            get(api::get_mail_settings).patch(api::update_mail_settings),
        )
        .route("/admin/mail/test", post(api::send_test_mail))
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            csrf_guard,
        ));

    let index = cfg.dist_dir.join("index.html");
    let static_files = ServeDir::new(&cfg.dist_dir).fallback(ServeFile::new(index.clone()));

    let app = Router::new()
        .nest("/api", api)
        .fallback_service(static_files)
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .with_state(state);

    let host = cfg
        .host
        .parse::<std::net::IpAddr>()
        .map_err(|e| anyhow::anyhow!("HOST 不是合法 IP 地址（{}）：{e}", cfg.host))?;
    let addr = SocketAddr::from((host, cfg.port));
    let listener = tokio::net::TcpListener::bind(addr).await?;

    tracing::info!("服务已启动 http://{addr}");
    tracing::info!(rp_id = %cfg.rp_id, rp_origin = %cfg.rp_origin, "WebAuthn 依赖方配置");
    if !index.exists() {
        tracing::warn!(dist = %cfg.dist_dir.display(), "前端产物不存在，仅提供 API（开发时请使用 Vite）");
    }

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
