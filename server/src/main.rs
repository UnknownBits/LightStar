mod api;
mod auth;
mod db;
mod error;
mod models;
mod passkey;
mod permissions;
mod repo;
mod state;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use axum::http::{header, HeaderValue, Method};
use axum::routing::{delete, get, patch, post};
use axum::Router;
use tower_http::cors::{AllowOrigin, CorsLayer};
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::TraceLayer;
use url::Url;

use crate::db::Db;
use crate::state::{AppState, FlowStore};

struct Config {
    port: u16,
    wb_endpoint: String,
    wb_key: String,
    jwt_secret: String,
    rp_id: String,
    rp_origin: Url,
    rp_name: String,
    extra_origins: Vec<Url>,
    cookie_secure: bool,
    dist_dir: PathBuf,
}

impl Config {
    fn from_env() -> anyhow::Result<Self> {
        let wb_endpoint = std::env::var("WB_ENDPOINT")
            .map_err(|_| anyhow::anyhow!("缺少环境变量 WB_ENDPOINT（云服务 endpoint）"))?;
        let wb_key = std::env::var("WB_KEY")
            .map_err(|_| anyhow::anyhow!("缺少环境变量 WB_KEY（云服务 publishable key）"))?;
        let jwt_secret =
            std::env::var("JWT_SECRET").map_err(|_| anyhow::anyhow!("缺少环境变量 JWT_SECRET"))?;
        if jwt_secret.len() < 32 {
            anyhow::bail!("JWT_SECRET 至少需要 32 个字符");
        }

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
            port: std::env::var("PORT")
                .ok()
                .and_then(|p| p.parse().ok())
                .unwrap_or(8080),
            wb_endpoint,
            wb_key,
            jwt_secret,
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
        })
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,tower_http=warn".into()),
        )
        .init();

    let cfg = Config::from_env()?;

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

    let state = AppState {
        db: Db::new(cfg.wb_endpoint.clone(), cfg.wb_key.clone()),
        flows: Arc::new(FlowStore::new()),
        jwt_secret: Arc::new(cfg.jwt_secret.clone()),
        cookie_secure: cfg.cookie_secure,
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

    let api = Router::new()
        .route("/health", get(api::health))
        .route("/auth/register", post(api::register))
        .route("/auth/login", post(api::login))
        .route("/auth/logout", post(api::logout))
        .route("/auth/me", get(api::me).patch(api::update_me).delete(api::delete_me))
        .route("/passkeys/register/begin", post(api::passkey_register_begin))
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
        .route("/admin/users", get(api::admin_users))
        .route("/admin/users/{id}/role", patch(api::admin_set_role))
        .route("/admin/users/{id}", patch(api::admin_update_user).delete(api::admin_delete_user))
        .route("/admin/users/{id}/permissions", get(api::admin_user_permissions).post(api::admin_set_permission))
        .route("/admin/users/{id}/permissions/{permission}", delete(api::admin_delete_permission));

    let index = cfg.dist_dir.join("index.html");
    let static_files = ServeDir::new(&cfg.dist_dir).fallback(ServeFile::new(index.clone()));

    let app = Router::new()
        .nest("/api", api)
        .fallback_service(static_files)
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .with_state(state);

    let addr = SocketAddr::from(([127, 0, 0, 1], cfg.port));
    let listener = tokio::net::TcpListener::bind(addr).await?;

    tracing::info!("服务已启动 http://{addr}");
    tracing::info!(rp_id = %cfg.rp_id, rp_origin = %cfg.rp_origin, "WebAuthn 依赖方配置");
    if !index.exists() {
        tracing::warn!(dist = %cfg.dist_dir.display(), "前端产物不存在，仅提供 API（开发时请使用 Vite）");
    }

    axum::serve(listener, app).await?;
    Ok(())
}
