//! HTTP 路由与写请求来源校验。

use std::path::PathBuf;

use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::{header, HeaderValue, Method, StatusCode};
use axum::middleware::Next;
use axum::response::Response;
use axum::routing::{delete, get, patch, post, put};
use axum::Router;
use tower_http::cors::{AllowOrigin, CorsLayer};
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::TraceLayer;

use crate::api;
use crate::error::ApiError;
use crate::state::AppState;

/// 组装完整的应用路由：`/api` + 前端静态文件兜底。
pub fn build(state: AppState, dist_dir: PathBuf) -> Router {
    let mut allowed_headers: Vec<HeaderValue> = Vec::new();
    for origin in &state.allowed_origins {
        if let Ok(value) = origin.parse::<HeaderValue>() {
            allowed_headers.push(value);
        }
    }

    let cors = CorsLayer::new()
        .allow_origin(AllowOrigin::list(allowed_headers))
        .allow_credentials(true)
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([header::AUTHORIZATION, header::CONTENT_TYPE]);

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
        .route("/users/{uid}/followers", get(api::list_followers))
        .route("/users/{uid}/following", get(api::list_following))
        .route(
            "/user/follows/{uid}",
            post(api::follow_user).delete(api::unfollow_user),
        )
        .route("/user/follows/status/{uid}", get(api::follow_status))
        .route("/friends/summary", get(api::friend_summary))
        .route(
            "/friends/settings",
            get(api::get_friend_settings).patch(api::update_friend_settings),
        )
        .route("/friends/status/{uid}", get(api::friend_status))
        .route("/friends/blocks", get(api::list_friend_blocks))
        .route(
            "/friends/blocks/{uid}",
            put(api::block_user).delete(api::unblock_user),
        )
        .route(
            "/friends/requests",
            get(api::list_friend_requests).post(api::create_friend_request),
        )
        .route(
            "/friends/requests/{id}/accept",
            post(api::accept_friend_request),
        )
        .route(
            "/friends/requests/{id}/decline",
            post(api::decline_friend_request),
        )
        .route("/friends/requests/{id}", delete(api::cancel_friend_request))
        .route("/friends", get(api::list_friends))
        .route("/friends/{uid}", delete(api::remove_friend))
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
        .route("/admin/oauth", get(api::get_oauth_settings))
        .route("/admin/oauth/{provider}", patch(api::update_oauth_settings))
        .route("/admin/audit-logs", get(api::list_audit_logs))
        .route("/post-categories", get(api::list_post_categories))
        .route(
            "/admin/post-categories",
            get(api::list_admin_post_categories).post(api::create_post_category),
        )
        .route(
            "/admin/post-categories/{id}",
            patch(api::update_post_category),
        )
        .route(
            "/posts",
            get(api::list_posts)
                .post(api::create_post)
                .layer(DefaultBodyLimit::max(512 * 1024)),
        )
        .route("/posts/mine", get(api::list_my_posts))
        .route("/admin/posts", get(api::list_admin_posts))
        .route(
            "/posts/{id}",
            get(api::get_post)
                .patch(api::update_post)
                .delete(api::delete_post)
                .layer(DefaultBodyLimit::max(512 * 1024)),
        )
        .route("/posts/{id}/moderate", post(api::moderate_post))
        .route(
            "/posts/{id}/comments",
            get(api::list_comments)
                .post(api::create_comment)
                .layer(DefaultBodyLimit::max(512 * 1024)),
        )
        .route("/posts/{id}/comments/{cid}", delete(api::delete_comment))
        .route(
            "/posts/{id}/comments/{cid}/moderate",
            post(api::moderate_comment),
        )
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            csrf_guard,
        ));

    let index = dist_dir.join("index.html");
    if !index.exists() {
        tracing::warn!(dist = %dist_dir.display(), "前端产物不存在，仅提供 API（开发时请使用 Vite）");
    }
    let static_files = ServeDir::new(&dist_dir).fallback(ServeFile::new(index));

    Router::new()
        .nest("/api", api)
        .fallback_service(static_files)
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .with_state(state)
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
