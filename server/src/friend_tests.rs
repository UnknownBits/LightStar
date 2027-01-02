//! 关注与好友系统 API 集成测试（真实 PostgreSQL）。
//!
//! 需要设置 `LIGHTSTAR_TEST_DATABASE_URL`，未设置时自动跳过：
//! `LIGHTSTAR_TEST_DATABASE_URL=postgres://... cargo test friend_tests:: -- --nocapture`

use std::path::PathBuf;
use std::sync::Arc;

use axum::body::Body;
use axum::http::{header, HeaderMap, Method, Request, StatusCode};
use axum::Router;
use serde_json::{json, Value};
use tower::ServiceExt;
use uuid::Uuid;

use crate::content_limit::ContentLimiter;
use crate::db::Db;
use crate::flow::FlowStore;
use crate::login_limit::LoginLimiter;
use crate::repo;
use crate::routes;
use crate::session::SessionStore;
use crate::state::AppState;

struct TestApp {
    db: Db,
    state: AppState,
    router: Router,
    users: Vec<String>,
    posts: Vec<String>,
}

struct TestResponse {
    status: StatusCode,
    headers: HeaderMap,
    body: Value,
}

impl TestResponse {
    #[track_caller]
    fn status(&self, expected: StatusCode) -> &Self {
        assert_eq!(self.status, expected, "响应状态不符，body = {}", self.body);
        self
    }

    fn error_code(&self) -> &str {
        self.body["error"]["code"].as_str().unwrap_or_default()
    }
}

impl TestApp {
    async fn new() -> Option<Self> {
        let Ok(url) = std::env::var("LIGHTSTAR_TEST_DATABASE_URL") else {
            eprintln!("跳过 PostgreSQL 集成测试：未设置 LIGHTSTAR_TEST_DATABASE_URL");
            return None;
        };
        if url.trim().is_empty() {
            return None;
        }
        let db = Db::connect(&url).await.expect("连接测试数据库失败");
        db.migrate().await.expect("执行迁移失败");

        let state = AppState {
            db: db.clone(),
            flows: Arc::new(FlowStore::new()),
            sessions: Arc::new(SessionStore::new()),
            login_limiter: LoginLimiter::memory(),
            content_limiter: ContentLimiter::memory(),
            cookie_secure: false,
            mailer: Some(Arc::new(crate::mailer::Mailer::new())),
            settings_key: None,
            rp_id: "localhost".to_string(),
            rp_name: "LightStar 测试".to_string(),
            allowed_origins: vec!["http://localhost:5173".to_string()],
        };
        let router = routes::build(state.clone(), PathBuf::from("missing-test-dist"));
        Some(Self {
            db,
            state,
            router,
            users: Vec::new(),
            posts: Vec::new(),
        })
    }

    async fn create_user(&mut self, role: &str) -> String {
        let email = format!("friend-test-{}@example.com", Uuid::new_v4());
        let suffix = Uuid::new_v4().simple().to_string();
        let display_name = format!("测试{}", &suffix[..8]);
        let user = repo::create_user(&self.db, &email, &display_name, None)
            .await
            .expect("创建测试用户失败");
        if role != "user" {
            sqlx::query(
                "INSERT INTO user_roles (user_id, role) VALUES ($1::uuid, $2) \
                 ON CONFLICT (user_id) DO UPDATE SET role = EXCLUDED.role",
            )
            .bind(&user.id)
            .bind(role)
            .execute(self.db.pool())
            .await
            .expect("设置测试用户角色失败");
        }
        self.users.push(user.id.clone());
        user.id
    }

    async fn deny(&self, user_id: &str, permission: &str) {
        sqlx::query(
            "INSERT INTO user_permission_overrides (user_id, permission, effect) \
             VALUES ($1::uuid, $2, 'deny') \
             ON CONFLICT (user_id, permission) DO UPDATE SET effect = 'deny'",
        )
        .bind(user_id)
        .bind(permission)
        .execute(self.db.pool())
        .await
        .expect("写入 deny 覆盖失败");
    }

    async fn set_status(&self, user_id: &str, status: &str) {
        sqlx::query("UPDATE app_users SET status = $1 WHERE id = $2::uuid")
            .bind(status)
            .bind(user_id)
            .execute(self.db.pool())
            .await
            .expect("更新账户状态失败");
    }

    async fn login(&self, user_id: &str) -> String {
        let sid = crate::session::new_session_id();
        self.state
            .sessions
            .create(&sid, user_id, "测试设备")
            .await
            .expect("创建测试会话失败");
        format!("lightstar_session={sid}")
    }

    async fn category_id(&self, slug: &str) -> String {
        repo::category_by_slug(&self.db, slug)
            .await
            .expect("查询种子板块失败")
            .unwrap_or_else(|| panic!("种子板块 {slug} 不存在"))
            .id
    }

    async fn get(&self, uri: &str, cookie: Option<&str>) -> TestResponse {
        self.send_raw(Method::GET, uri, cookie, None).await
    }

    async fn delete(&self, uri: &str, cookie: Option<&str>) -> TestResponse {
        self.send_raw(Method::DELETE, uri, cookie, None).await
    }

    async fn post(&self, uri: &str, cookie: Option<&str>, body: Value) -> TestResponse {
        self.send_raw(
            Method::POST,
            uri,
            cookie,
            Some(serde_json::to_vec(&body).unwrap()),
        )
        .await
    }

    async fn patch(&self, uri: &str, cookie: Option<&str>, body: Value) -> TestResponse {
        self.send_raw(
            Method::PATCH,
            uri,
            cookie,
            Some(serde_json::to_vec(&body).unwrap()),
        )
        .await
    }

    async fn put(&self, uri: &str, cookie: Option<&str>, body: Value) -> TestResponse {
        self.send_raw(
            Method::PUT,
            uri,
            cookie,
            Some(serde_json::to_vec(&body).unwrap()),
        )
        .await
    }

    async fn send_raw(
        &self,
        method: Method,
        uri: &str,
        cookie: Option<&str>,
        body: Option<Vec<u8>>,
    ) -> TestResponse {
        let mut builder = Request::builder().method(method).uri(uri);
        if let Some(cookie) = cookie {
            builder = builder.header(header::COOKIE, cookie);
        }
        let body = match body {
            Some(bytes) => {
                builder = builder.header(header::CONTENT_TYPE, "application/json");
                Body::from(bytes)
            }
            None => Body::empty(),
        };
        let response = self
            .router
            .clone()
            .oneshot(builder.body(body).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let body = if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes)
                .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).to_string()))
        };
        TestResponse {
            status,
            headers,
            body,
        }
    }

    async fn count_follow_rows(&self, first: &str, second: &str) -> i64 {
        sqlx::query_scalar(
            "SELECT count(*) FROM user_follows \
             WHERE (follower_id = $1::uuid AND followee_id = $2::uuid) \
                OR (follower_id = $2::uuid AND followee_id = $1::uuid)",
        )
        .bind(first)
        .bind(second)
        .fetch_one(self.db.pool())
        .await
        .unwrap()
    }

    async fn cleanup(&self) {
        if self.users.is_empty() && self.posts.is_empty() {
            return;
        }
        let mut text_ids = self.users.clone();
        text_ids.extend(self.posts.iter().cloned());
        sqlx::query(
            "DELETE FROM audit_logs WHERE actor_id = ANY($1::text[]) OR target_id = ANY($1::text[])",
        )
        .bind(&text_ids)
        .execute(self.db.pool())
        .await
        .unwrap();
        if !self.posts.is_empty() {
            sqlx::query("DELETE FROM posts WHERE id::text = ANY($1::text[])")
                .bind(&self.posts)
                .execute(self.db.pool())
                .await
                .unwrap();
        }
        if !self.users.is_empty() {
            sqlx::query("DELETE FROM posts WHERE author_id::text = ANY($1::text[])")
                .bind(&self.users)
                .execute(self.db.pool())
                .await
                .unwrap();
            sqlx::query("DELETE FROM app_users WHERE id::text = ANY($1::text[])")
                .bind(&self.users)
                .execute(self.db.pool())
                .await
                .unwrap();
        }
    }
}

#[tokio::test]
async fn follow_unfollow_status_lists_rates_and_disabled_accounts() {
    let Some(mut app) = TestApp::new().await else {
        return;
    };
    let alice = app.create_user("user").await;
    let bob = app.create_user("user").await;
    let disabled = app.create_user("user").await;
    let alice_cookie = app.login(&alice).await;
    let bob_cookie = app.login(&bob).await;
    let disabled_cookie = app.login(&disabled).await;
    app.set_status(&disabled, "disabled").await;

    // 未登录 / 非法参数 / 目标校验。
    app.post(&format!("/api/user/follows/{bob}"), None, json!({}))
        .await
        .status(StatusCode::UNAUTHORIZED);
    app.post(
        "/api/user/follows/not-a-uuid",
        Some(&alice_cookie),
        json!({}),
    )
    .await
    .status(StatusCode::BAD_REQUEST);
    app.post(
        &format!("/api/user/follows/{alice}"),
        Some(&alice_cookie),
        json!({}),
    )
    .await
    .status(StatusCode::BAD_REQUEST);
    app.post(
        "/api/user/follows/00000000-0000-0000-0000-000000000000",
        Some(&alice_cookie),
        json!({}),
    )
    .await
    .status(StatusCode::NOT_FOUND);
    app.post(
        &format!("/api/user/follows/{disabled}"),
        Some(&alice_cookie),
        json!({}),
    )
    .await
    .status(StatusCode::FORBIDDEN);
    // 禁用账户无法关注别人（认证层直接拒绝）。
    app.post(
        &format!("/api/user/follows/{bob}"),
        Some(&disabled_cookie),
        json!({}),
    )
    .await
    .status(StatusCode::FORBIDDEN);

    // A 关注 B：单向生效，幂等。
    app.post(
        &format!("/api/user/follows/{bob}"),
        Some(&alice_cookie),
        json!({}),
    )
    .await
    .status(StatusCode::OK);
    app.post(
        &format!("/api/user/follows/{bob}"),
        Some(&alice_cookie),
        json!({}),
    )
    .await
    .status(StatusCode::OK);
    let res = app
        .get(
            &format!("/api/user/follows/status/{bob}"),
            Some(&alice_cookie),
        )
        .await;
    res.status(StatusCode::OK);
    assert_eq!(
        res.body,
        json!({ "following": true, "followed_by": false, "mutual": false })
    );
    let res = app
        .get(
            &format!("/api/user/follows/status/{alice}"),
            Some(&bob_cookie),
        )
        .await;
    res.status(StatusCode::OK);
    assert_eq!(
        res.body,
        json!({ "following": false, "followed_by": true, "mutual": false })
    );
    // 自己查询自己返回全 false。
    let res = app
        .get(
            &format!("/api/user/follows/status/{alice}"),
            Some(&alice_cookie),
        )
        .await;
    res.status(StatusCode::OK);
    assert_eq!(
        res.body,
        json!({ "following": false, "followed_by": false, "mutual": false })
    );

    // B 回关后成为互关。
    app.post(
        &format!("/api/user/follows/{alice}"),
        Some(&bob_cookie),
        json!({}),
    )
    .await
    .status(StatusCode::OK);
    let res = app
        .get(
            &format!("/api/user/follows/status/{bob}"),
            Some(&alice_cookie),
        )
        .await;
    assert_eq!(
        res.body,
        json!({ "following": true, "followed_by": true, "mutual": true })
    );

    // 主页计数与关注 / 粉丝列表。
    let res = app
        .get(&format!("/api/users/{bob}"), Some(&alice_cookie))
        .await;
    res.status(StatusCode::OK);
    assert_eq!(res.body["followers_count"], json!(1));
    assert_eq!(res.body["following_count"], json!(1));
    assert!(res.body.get("email").is_none());

    let res = app
        .get(&format!("/api/users/{bob}/followers"), Some(&alice_cookie))
        .await;
    res.status(StatusCode::OK);
    let users = res.body["users"].as_array().unwrap();
    assert_eq!(users.len(), 1);
    assert_eq!(users[0]["id"], json!(alice));
    assert!(users[0].get("display_name").is_some());
    assert!(users[0].get("email").is_none());

    let res = app
        .get(&format!("/api/users/{alice}/following"), Some(&bob_cookie))
        .await;
    res.status(StatusCode::OK);
    assert_eq!(res.body["users"][0]["id"], json!(bob));
    // 未登录不能看列表/状态；非法游标 400。
    app.get(&format!("/api/users/{bob}/followers"), None)
        .await
        .status(StatusCode::UNAUTHORIZED);
    app.get(
        &format!("/api/users/{bob}/followers?cursor=not-a-cursor"),
        Some(&alice_cookie),
    )
    .await
    .status(StatusCode::BAD_REQUEST);

    // 增加第三个关注者测试 limit=1 游标分页。
    let carol = app.create_user("user").await;
    let carol_cookie = app.login(&carol).await;
    app.post(
        &format!("/api/user/follows/{bob}"),
        Some(&carol_cookie),
        json!({}),
    )
    .await
    .status(StatusCode::OK);
    let res = app
        .get(
            &format!("/api/users/{bob}/followers?limit=1"),
            Some(&alice_cookie),
        )
        .await;
    res.status(StatusCode::OK);
    let first_page = res.body["users"].as_array().unwrap();
    assert_eq!(first_page.len(), 1);
    let first_page_id = first_page[0]["id"].clone();
    let cursor = res.body["next_cursor"].as_str().expect("应有下一页游标");
    let res = app
        .get(
            &format!("/api/users/{bob}/followers?limit=1&cursor={cursor}"),
            Some(&alice_cookie),
        )
        .await;
    res.status(StatusCode::OK);
    let second_page = res.body["users"].as_array().unwrap();
    assert_eq!(second_page.len(), 1);
    assert_ne!(second_page[0]["id"], first_page_id);

    // 取关：A 取消关注后保留 B 对 A 的单向关注；重复取关幂等。
    app.delete(&format!("/api/user/follows/{bob}"), Some(&alice_cookie))
        .await
        .status(StatusCode::OK);
    app.delete(&format!("/api/user/follows/{bob}"), Some(&alice_cookie))
        .await
        .status(StatusCode::OK);
    let res = app
        .get(
            &format!("/api/user/follows/status/{bob}"),
            Some(&alice_cookie),
        )
        .await;
    assert_eq!(
        res.body,
        json!({ "following": false, "followed_by": true, "mutual": false })
    );

    app.cleanup().await;
}

#[tokio::test]
async fn following_feed_only_returns_followees_published_posts() {
    let Some(mut app) = TestApp::new().await else {
        return;
    };
    let alice = app.create_user("user").await;
    let bob = app.create_user("user").await;
    let carol = app.create_user("user").await;
    let alice_cookie = app.login(&alice).await;
    let bob_cookie = app.login(&bob).await;
    let carol_cookie = app.login(&carol).await;
    let guide = app.category_id("guide").await;

    async fn create_post(app: &mut TestApp, cookie: &str, guide: &str, title: &str) -> String {
        let res = app
            .post(
                "/api/posts",
                Some(cookie),
                json!({ "category_id": guide, "title": title, "content": "正文" }),
            )
            .await;
        res.status(StatusCode::OK);
        let id = res.body["post"]["id"].as_str().unwrap().to_string();
        app.posts.push(id.clone());
        id
    }

    let alice_post = create_post(&mut app, &alice_cookie, &guide, "Alice 自己的帖子").await;
    let bob_post = create_post(&mut app, &bob_cookie, &guide, "Bob 的帖子").await;
    let carol_public = create_post(&mut app, &carol_cookie, &guide, "Carol 公开帖子").await;
    let carol_hidden = create_post(&mut app, &carol_cookie, &guide, "Carol 隐藏帖子").await;
    let carol_deleted = create_post(&mut app, &carol_cookie, &guide, "Carol 删除帖子").await;
    sqlx::query("UPDATE posts SET status = 'hidden' WHERE id = $1::uuid")
        .bind(&carol_hidden)
        .execute(app.db.pool())
        .await
        .unwrap();
    app.delete(&format!("/api/posts/{carol_deleted}"), Some(&carol_cookie))
        .await
        .status(StatusCode::OK);

    // 参数校验：游客 401；feed 与 author 互斥；非法 feed 400。
    app.get("/api/posts?feed=following", None)
        .await
        .status(StatusCode::UNAUTHORIZED);
    app.get(
        &format!("/api/posts?feed=following&author={bob}"),
        Some(&alice_cookie),
    )
    .await
    .status(StatusCode::BAD_REQUEST);
    app.get("/api/posts?feed=bogus", Some(&alice_cookie))
        .await
        .status(StatusCode::BAD_REQUEST);

    // 没关注任何人：空列表。
    let res = app
        .get("/api/posts?feed=following&limit=50", Some(&alice_cookie))
        .await;
    res.status(StatusCode::OK);
    assert!(res.body["posts"].as_array().unwrap().is_empty());

    // A 只关注 Bob：只看到 Bob 的帖子，看不到自己的或 Carol 的。
    app.post(
        &format!("/api/user/follows/{bob}"),
        Some(&alice_cookie),
        json!({}),
    )
    .await
    .status(StatusCode::OK);
    let res = app
        .get("/api/posts?feed=following&limit=50", Some(&alice_cookie))
        .await;
    res.status(StatusCode::OK);
    let ids: Vec<&str> = res.body["posts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|post| post["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, vec![bob_post.as_str()]);
    assert!(!ids.contains(&alice_post.as_str()));

    // A 再关注 Carol：隐藏与已删除帖子不会进入关注流。
    app.post(
        &format!("/api/user/follows/{carol}"),
        Some(&alice_cookie),
        json!({}),
    )
    .await
    .status(StatusCode::OK);
    let res = app
        .get("/api/posts?feed=following&limit=50", Some(&alice_cookie))
        .await;
    res.status(StatusCode::OK);
    let ids: Vec<&str> = res.body["posts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|post| post["id"].as_str().unwrap())
        .collect();
    assert!(ids.contains(&bob_post.as_str()));
    assert!(ids.contains(&carol_public.as_str()));
    assert!(!ids.contains(&carol_hidden.as_str()));
    assert!(!ids.contains(&carol_deleted.as_str()));
    assert!(!ids.contains(&alice_post.as_str()));

    // 取关 Bob 后，关注流不再包含 Bob。
    app.delete(&format!("/api/user/follows/{bob}"), Some(&alice_cookie))
        .await
        .status(StatusCode::OK);
    let res = app
        .get("/api/posts?feed=following&limit=50", Some(&alice_cookie))
        .await;
    res.status(StatusCode::OK);
    let ids: Vec<&str> = res.body["posts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|post| post["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, vec![carol_public.as_str()]);

    app.cleanup().await;
}

#[tokio::test]
async fn friend_request_accept_auto_mutual_follow_cooldown_and_privacy() {
    let Some(mut app) = TestApp::new().await else {
        return;
    };
    let alice = app.create_user("user").await;
    let bob = app.create_user("user").await;
    let nobody = app.create_user("user").await;
    let disabled = app.create_user("user").await;
    let denied = app.create_user("user").await;
    let alice_cookie = app.login(&alice).await;
    let bob_cookie = app.login(&bob).await;
    let nobody_cookie = app.login(&nobody).await;
    app.set_status(&disabled, "disabled").await;
    app.deny(&denied, "friend:manage").await;

    // 校验：非法 UUID / 自己 / 不存在 / 无权限 / 禁用 / 附言 NUL。
    app.post(
        "/api/friends/requests",
        Some(&alice_cookie),
        json!({ "user_id": "bad" }),
    )
    .await
    .status(StatusCode::BAD_REQUEST);
    app.post(
        "/api/friends/requests",
        Some(&alice_cookie),
        json!({ "user_id": alice }),
    )
    .await
    .status(StatusCode::BAD_REQUEST);
    app.post(
        "/api/friends/requests",
        Some(&alice_cookie),
        json!({ "user_id": "00000000-0000-0000-0000-000000000000" }),
    )
    .await
    .status(StatusCode::NOT_FOUND);
    app.post(
        "/api/friends/requests",
        Some(&alice_cookie),
        json!({ "user_id": disabled }),
    )
    .await
    .status(StatusCode::FORBIDDEN);
    app.post(
        "/api/friends/requests",
        Some(&alice_cookie),
        json!({ "user_id": denied }),
    )
    .await
    .status(StatusCode::FORBIDDEN);
    app.post(
        "/api/friends/requests",
        Some(&alice_cookie),
        json!({ "user_id": bob, "message": "你好\0" }),
    )
    .await
    .status(StatusCode::BAD_REQUEST);
    app.post(
        "/api/friends/requests",
        Some(&alice_cookie),
        json!({ "user_id": bob, "message": " 星 ".repeat(121) }),
    )
    .await
    .status(StatusCode::BAD_REQUEST);

    // 直接申请（双方没有任何关注关系）：不自动关注，仅 pending。
    let res = app
        .post(
            "/api/friends/requests",
            Some(&alice_cookie),
            json!({ "user_id": bob, "message": "  一起玩吗  " }),
        )
        .await;
    res.status(StatusCode::OK);
    assert_eq!(res.body["status"], json!("pending"));
    assert_eq!(res.body["relationship"]["status"], json!("pending"));
    assert_eq!(res.body["relationship"]["direction"], json!("outgoing"));
    assert_eq!(res.body["relationship"]["message"], json!("一起玩吗"));
    let relationship_id = res.body["relationship"]["relationship_id"]
        .as_str()
        .unwrap()
        .to_string();
    let res = app
        .get(
            &format!("/api/user/follows/status/{bob}"),
            Some(&alice_cookie),
        )
        .await;
    assert_eq!(
        res.body,
        json!({ "following": false, "followed_by": false, "mutual": false })
    );

    // 同方向重复申请幂等，不重置附言。
    let res = app
        .post(
            "/api/friends/requests",
            Some(&alice_cookie),
            json!({ "user_id": bob, "message": "新留言" }),
        )
        .await;
    res.status(StatusCode::OK);
    assert_eq!(res.body["status"], json!("pending"));
    assert_eq!(
        res.body["relationship"]["relationship_id"],
        json!(relationship_id)
    );
    assert_eq!(res.body["relationship"]["message"], json!("一起玩吗"));

    // 列表与状态。
    let res = app
        .get(
            "/api/friends/requests?direction=incoming",
            Some(&bob_cookie),
        )
        .await;
    res.status(StatusCode::OK);
    assert_eq!(res.body["requests"].as_array().unwrap().len(), 1);
    assert_eq!(res.body["requests"][0]["user"]["id"], json!(alice));
    assert_eq!(res.body["requests"][0]["message"], json!("一起玩吗"));
    assert!(res.body["requests"][0]["user"].get("email").is_none());
    let res = app
        .get(
            "/api/friends/requests?direction=outgoing",
            Some(&alice_cookie),
        )
        .await;
    res.status(StatusCode::OK);
    assert_eq!(
        res.body["requests"][0]["relationship_id"],
        json!(relationship_id)
    );
    let res = app.get("/api/friends/summary", Some(&bob_cookie)).await;
    res.status(StatusCode::OK);
    assert_eq!(res.body["incoming"], json!(1));
    assert_eq!(res.body["outgoing"], json!(0));
    assert_eq!(res.body["request_policy"], json!("everyone"));
    let res = app
        .get(&format!("/api/friends/status/{alice}"), Some(&bob_cookie))
        .await;
    assert_eq!(
        res.body,
        json!({ "status": "incoming_pending", "relationship_id": relationship_id })
    );

    // 无权限账户调用好友接口 403；未登录 401；非法 direction 400。
    app.get("/api/friends/summary", Some(&app.login(&denied).await))
        .await
        .status(StatusCode::FORBIDDEN);
    app.get("/api/friends/summary", None)
        .await
        .status(StatusCode::UNAUTHORIZED);
    app.get("/api/friends/requests?direction=bogus", Some(&alice_cookie))
        .await
        .status(StatusCode::BAD_REQUEST);

    // 非 addressee 不能接受 / 拒绝；非法 ID 400；不存在 404。
    app.post(
        &format!("/api/friends/requests/{relationship_id}/accept"),
        Some(&alice_cookie),
        json!({}),
    )
    .await
    .status(StatusCode::NOT_FOUND);
    app.post(
        &format!("/api/friends/requests/{relationship_id}/decline"),
        Some(&alice_cookie),
        json!({}),
    )
    .await
    .status(StatusCode::NOT_FOUND);
    app.post(
        "/api/friends/requests/bad/accept",
        Some(&bob_cookie),
        json!({}),
    )
    .await
    .status(StatusCode::BAD_REQUEST);

    // Bob 接受：成为好友并自动补齐双向关注。
    let res = app
        .post(
            &format!("/api/friends/requests/{relationship_id}/accept"),
            Some(&bob_cookie),
            json!({}),
        )
        .await;
    res.status(StatusCode::OK);
    assert_eq!(res.body["friend"]["user"]["id"], json!(alice));
    assert_eq!(
        res.body["friend"]["relationship_id"],
        json!(relationship_id)
    );
    let res = app
        .get(
            &format!("/api/user/follows/status/{bob}"),
            Some(&alice_cookie),
        )
        .await;
    assert_eq!(
        res.body,
        json!({ "following": true, "followed_by": true, "mutual": true })
    );
    assert_eq!(app.count_follow_rows(&alice, &bob).await, 2);
    let res = app
        .get(&format!("/api/friends/status/{bob}"), Some(&alice_cookie))
        .await;
    assert_eq!(
        res.body,
        json!({ "status": "friends", "relationship_id": relationship_id })
    );
    let res = app.get("/api/friends", Some(&alice_cookie)).await;
    res.status(StatusCode::OK);
    assert_eq!(res.body["friends"].as_array().unwrap().len(), 1);
    assert_eq!(res.body["friends"][0]["user"]["id"], json!(bob));
    assert!(res.body["friends"][0]["since"].is_string());

    // 接受幂等；已好友重复申请返回 accepted，不新增关系行。
    app.post(
        &format!("/api/friends/requests/{relationship_id}/accept"),
        Some(&bob_cookie),
        json!({}),
    )
    .await
    .status(StatusCode::OK);
    let res = app
        .post(
            "/api/friends/requests",
            Some(&alice_cookie),
            json!({ "user_id": bob }),
        )
        .await;
    res.status(StatusCode::OK);
    assert_eq!(res.body["status"], json!("accepted"));

    // 好友状态下不能直接取消关注；删除好友后保留互关，再取关成功。
    app.delete(&format!("/api/user/follows/{bob}"), Some(&alice_cookie))
        .await
        .status(StatusCode::CONFLICT);
    app.delete(&format!("/api/friends/{bob}"), Some(&alice_cookie))
        .await
        .status(StatusCode::OK);
    let res = app
        .get(&format!("/api/friends/status/{bob}"), Some(&alice_cookie))
        .await;
    assert_eq!(res.body["status"], json!("none"));
    let res = app
        .get(
            &format!("/api/user/follows/status/{bob}"),
            Some(&alice_cookie),
        )
        .await;
    assert_eq!(
        res.body,
        json!({ "following": true, "followed_by": true, "mutual": true })
    );
    app.delete(&format!("/api/user/follows/{bob}"), Some(&alice_cookie))
        .await
        .status(StatusCode::OK);
    let res = app
        .get(
            &format!("/api/user/follows/status/{bob}"),
            Some(&alice_cookie),
        )
        .await;
    assert_eq!(
        res.body,
        json!({ "following": false, "followed_by": true, "mutual": false })
    );

    // 反向 pending 自动接受并补齐互关（当前 B 单向关注 A）。
    let res = app
        .post(
            "/api/friends/requests",
            Some(&alice_cookie),
            json!({ "user_id": bob, "message": "再来" }),
        )
        .await;
    res.status(StatusCode::OK);
    assert_eq!(res.body["status"], json!("pending"));
    let auto_id = res.body["relationship"]["relationship_id"]
        .as_str()
        .unwrap()
        .to_string();
    let res = app
        .post(
            "/api/friends/requests",
            Some(&bob_cookie),
            json!({ "user_id": alice }),
        )
        .await;
    res.status(StatusCode::OK);
    assert_eq!(res.body["status"], json!("accepted"));
    assert_eq!(res.body["relationship"]["relationship_id"], json!(auto_id));
    let res = app
        .get(
            &format!("/api/user/follows/status/{alice}"),
            Some(&bob_cookie),
        )
        .await;
    assert_eq!(
        res.body,
        json!({ "following": true, "followed_by": true, "mutual": true })
    );

    // 拒绝 + 24h 冷却 + 到期后复用同一行重新申请 + 撤销。
    app.delete(&format!("/api/friends/{alice}"), Some(&bob_cookie))
        .await
        .status(StatusCode::OK);
    let res = app
        .post(
            "/api/friends/requests",
            Some(&alice_cookie),
            json!({ "user_id": bob, "message": "旧留言" }),
        )
        .await;
    res.status(StatusCode::OK);
    let declined_id = res.body["relationship"]["relationship_id"]
        .as_str()
        .unwrap()
        .to_string();
    app.post(
        &format!("/api/friends/requests/{declined_id}/decline"),
        Some(&bob_cookie),
        json!({}),
    )
    .await
    .status(StatusCode::OK);
    // 拒绝后附言被清空，发送方/接收方列表都不再有该 pending。
    let stored: Option<String> =
        sqlx::query_scalar("SELECT request_message FROM friend_relationships WHERE id = $1::uuid")
            .bind(&declined_id)
            .fetch_one(app.db.pool())
            .await
            .unwrap();
    assert!(stored.is_none());
    let res = app
        .post(
            "/api/friends/requests",
            Some(&alice_cookie),
            json!({ "user_id": bob }),
        )
        .await;
    res.status(StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(res.error_code(), "rate_limited");
    let retry_after: u64 = res
        .headers
        .get(header::RETRY_AFTER)
        .unwrap()
        .to_str()
        .unwrap()
        .parse()
        .unwrap();
    assert!(retry_after > 0 && retry_after <= 24 * 3600);
    // 拒绝期间不能取消关注好友（当前已非好友，可以取消）。
    sqlx::query(
        "UPDATE friend_relationships \
         SET responded_at = now() - interval '25 hours', updated_at = now() - interval '25 hours' \
         WHERE id = $1::uuid",
    )
    .bind(&declined_id)
    .execute(app.db.pool())
    .await
    .unwrap();
    let res = app
        .post(
            "/api/friends/requests",
            Some(&alice_cookie),
            json!({ "user_id": bob, "message": "新留言" }),
        )
        .await;
    res.status(StatusCode::OK);
    assert_eq!(res.body["status"], json!("pending"));
    assert_eq!(
        res.body["relationship"]["relationship_id"],
        json!(declined_id)
    );
    assert_eq!(res.body["relationship"]["message"], json!("新留言"));
    // 撤销：仅 requester 可撤销，撤销后行被删除，可立即重新申请。
    app.delete(
        &format!("/api/friends/requests/{declined_id}"),
        Some(&bob_cookie),
    )
    .await
    .status(StatusCode::NOT_FOUND);
    app.delete(
        &format!("/api/friends/requests/{declined_id}"),
        Some(&alice_cookie),
    )
    .await
    .status(StatusCode::OK);
    let count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM friend_relationships WHERE id = $1::uuid")
            .bind(&declined_id)
            .fetch_one(app.db.pool())
            .await
            .unwrap();
    assert_eq!(count, 0);

    // 隐私设置：nobody 时拒绝新申请；自己仍可查看设置；非法策略 400。
    let res = app
        .patch(
            "/api/friends/settings",
            Some(&nobody_cookie),
            json!({ "request_policy": "nobody" }),
        )
        .await;
    res.status(StatusCode::OK);
    assert_eq!(res.body["request_policy"], json!("nobody"));
    let res = app.get("/api/friends/settings", Some(&nobody_cookie)).await;
    assert_eq!(res.body["request_policy"], json!("nobody"));
    app.patch(
        "/api/friends/settings",
        Some(&nobody_cookie),
        json!({ "request_policy": "friends" }),
    )
    .await
    .status(StatusCode::BAD_REQUEST);
    app.post(
        "/api/friends/requests",
        Some(&alice_cookie),
        json!({ "user_id": nobody }),
    )
    .await
    .status(StatusCode::FORBIDDEN);

    // 注销级联：删除 alice 后，关系与关注行一并清理。
    assert!(repo::delete_user(&app.db, &alice).await.unwrap());
    let relations: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM friend_relationships \
         WHERE user_a = $1::uuid OR user_b = $1::uuid",
    )
    .bind(&alice)
    .fetch_one(app.db.pool())
    .await
    .unwrap();
    assert_eq!(relations, 0);
    let follows: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM user_follows WHERE follower_id = $1::uuid OR followee_id = $1::uuid",
    )
    .bind(&alice)
    .fetch_one(app.db.pool())
    .await
    .unwrap();
    assert_eq!(follows, 0);

    app.cleanup().await;
}

#[tokio::test]
async fn block_unblock_priority_and_concurrent_mutual_requests() {
    let Some(mut app) = TestApp::new().await else {
        return;
    };
    let alice = app.create_user("user").await;
    let bob = app.create_user("user").await;
    let carol = app.create_user("user").await;
    let dave = app.create_user("user").await;
    let disabled = app.create_user("user").await;
    let alice_cookie = app.login(&alice).await;
    let bob_cookie = app.login(&bob).await;
    let carol_cookie = app.login(&carol).await;
    let disabled_cookie = app.login(&disabled).await;
    app.set_status(&disabled, "disabled").await;

    // A/B 先互关并成为好友；随后 A 拉黑 B。
    app.post(
        &format!("/api/user/follows/{bob}"),
        Some(&alice_cookie),
        json!({}),
    )
    .await
    .status(StatusCode::OK);
    app.post(
        &format!("/api/user/follows/{alice}"),
        Some(&bob_cookie),
        json!({}),
    )
    .await
    .status(StatusCode::OK);
    let res = app
        .post(
            "/api/friends/requests",
            Some(&alice_cookie),
            json!({ "user_id": bob, "message": "好友申请" }),
        )
        .await;
    res.status(StatusCode::OK);
    let relation_id = res.body["relationship"]["relationship_id"]
        .as_str()
        .unwrap()
        .to_string();
    app.post(
        &format!("/api/friends/requests/{relation_id}/accept"),
        Some(&bob_cookie),
        json!({}),
    )
    .await
    .status(StatusCode::OK);

    app.put(
        &format!("/api/friends/blocks/{bob}"),
        Some(&alice_cookie),
        json!({}),
    )
    .await
    .status(StatusCode::OK);
    // 好友关系变为 blocked、双向关注被删除。
    let res = app
        .get(&format!("/api/friends/status/{bob}"), Some(&alice_cookie))
        .await;
    assert_eq!(
        res.body,
        json!({ "status": "blocked_by_me", "relationship_id": relation_id })
    );
    let res = app
        .get(&format!("/api/friends/status/{alice}"), Some(&bob_cookie))
        .await;
    assert_eq!(
        res.body,
        json!({ "status": "none", "relationship_id": null })
    );
    assert_eq!(app.count_follow_rows(&alice, &bob).await, 0);
    let stored: (String, Option<String>) = sqlx::query_as(
        "SELECT status, request_message FROM friend_relationships WHERE id = $1::uuid",
    )
    .bind(&relation_id)
    .fetch_one(app.db.pool())
    .await
    .unwrap();
    assert_eq!(stored.0, "blocked");
    assert!(stored.1.is_none());

    // 被拉黑方看不到拉黑事实：关注/申请被统一拒绝；再次拉黑不覆盖原拉黑方。
    app.post(
        &format!("/api/user/follows/{alice}"),
        Some(&bob_cookie),
        json!({}),
    )
    .await
    .status(StatusCode::FORBIDDEN);
    app.post(
        "/api/friends/requests",
        Some(&bob_cookie),
        json!({ "user_id": alice }),
    )
    .await
    .status(StatusCode::FORBIDDEN);
    app.put(
        &format!("/api/friends/blocks/{alice}"),
        Some(&bob_cookie),
        json!({}),
    )
    .await
    .status(StatusCode::OK);
    let blocker: String = sqlx::query_scalar(
        "SELECT requester_id::text FROM friend_relationships WHERE id = $1::uuid",
    )
    .bind(&relation_id)
    .fetch_one(app.db.pool())
    .await
    .unwrap();
    assert_eq!(blocker, alice, "被拉黑方再次拉黑不得覆盖原拉黑方");
    let res = app.get("/api/friends/blocks", Some(&bob_cookie)).await;
    res.status(StatusCode::OK);
    assert!(res.body["blocks"].as_array().unwrap().is_empty());
    let res = app.get("/api/friends/blocks", Some(&alice_cookie)).await;
    res.status(StatusCode::OK);
    assert_eq!(res.body["blocks"][0]["user"]["id"], json!(bob));

    // 被拉黑方不能解除；拉黑方解除后双方回到无关系（不恢复关注/好友），B 可重新关注。
    app.delete(&format!("/api/friends/blocks/{alice}"), Some(&bob_cookie))
        .await
        .status(StatusCode::NOT_FOUND);
    app.delete(&format!("/api/friends/blocks/{bob}"), Some(&alice_cookie))
        .await
        .status(StatusCode::OK);
    let res = app
        .get(&format!("/api/friends/status/{bob}"), Some(&alice_cookie))
        .await;
    assert_eq!(
        res.body,
        json!({ "status": "none", "relationship_id": null })
    );
    assert_eq!(app.count_follow_rows(&alice, &bob).await, 0);
    app.post(
        &format!("/api/user/follows/{alice}"),
        Some(&bob_cookie),
        json!({}),
    )
    .await
    .status(StatusCode::OK);

    // pending 状态被拉黑：消息清空、状态 blocked；declined 状态被拉黑同样生效。
    let res = app
        .post(
            "/api/friends/requests",
            Some(&carol_cookie),
            json!({ "user_id": alice, "message": "待处理" }),
        )
        .await;
    res.status(StatusCode::OK);
    let pending_id = res.body["relationship"]["relationship_id"]
        .as_str()
        .unwrap()
        .to_string();
    app.put(
        &format!("/api/friends/blocks/{carol}"),
        Some(&alice_cookie),
        json!({}),
    )
    .await
    .status(StatusCode::OK);
    let stored: (String, Option<String>, String) = sqlx::query_as(
        "SELECT status, request_message, requester_id::text FROM friend_relationships WHERE id = $1::uuid",
    )
    .bind(&pending_id)
    .fetch_one(app.db.pool())
    .await
    .unwrap();
    assert_eq!(stored.0, "blocked");
    assert!(stored.1.is_none());
    assert_eq!(stored.2, alice);

    let res = app
        .post("/api/friends/requests", None, json!({ "user_id": bob }))
        .await;
    // dave 没有会话，按未登录 401 校验，再创建会话完成 declined 流程。
    res.status(StatusCode::UNAUTHORIZED);
    let dave_cookie = app.login(&dave).await;
    let res = app
        .post(
            "/api/friends/requests",
            Some(&dave_cookie),
            json!({ "user_id": bob }),
        )
        .await;
    res.status(StatusCode::OK);
    let declined_id = res.body["relationship"]["relationship_id"]
        .as_str()
        .unwrap()
        .to_string();
    app.post(
        &format!("/api/friends/requests/{declined_id}/decline"),
        Some(&bob_cookie),
        json!({}),
    )
    .await
    .status(StatusCode::OK);
    app.put(
        &format!("/api/friends/blocks/{dave}"),
        Some(&bob_cookie),
        json!({}),
    )
    .await
    .status(StatusCode::OK);
    let stored: String =
        sqlx::query_scalar("SELECT status FROM friend_relationships WHERE id = $1::uuid")
            .bind(&declined_id)
            .fetch_one(app.db.pool())
            .await
            .unwrap();
    assert_eq!(stored, "blocked");

    // 禁用账户可以被正常用户拉黑 / 解除；禁用账户自身无法调用拉黑（认证层拒绝）。
    app.put(
        &format!("/api/friends/blocks/{disabled}"),
        Some(&alice_cookie),
        json!({}),
    )
    .await
    .status(StatusCode::OK);
    let res = app
        .get(
            &format!("/api/friends/status/{disabled}"),
            Some(&alice_cookie),
        )
        .await;
    assert_eq!(res.body["status"], json!("blocked_by_me"));
    app.delete(
        &format!("/api/friends/blocks/{disabled}"),
        Some(&alice_cookie),
    )
    .await
    .status(StatusCode::OK);
    app.put(
        &format!("/api/friends/blocks/{alice}"),
        Some(&disabled_cookie),
        json!({}),
    )
    .await
    .status(StatusCode::FORBIDDEN);
    // 拉黑自己 400，目标不存在 404。
    app.put(
        &format!("/api/friends/blocks/{alice}"),
        Some(&alice_cookie),
        json!({}),
    )
    .await
    .status(StatusCode::BAD_REQUEST);
    app.put(
        "/api/friends/blocks/00000000-0000-0000-0000-000000000000",
        Some(&alice_cookie),
        json!({}),
    )
    .await
    .status(StatusCode::NOT_FOUND);

    // 并发互发好友申请：最终收敛为 accepted，且双方互关。
    let erin = app.create_user("user").await;
    let frank = app.create_user("user").await;
    let erin_cookie = app.login(&erin).await;
    let frank_cookie = app.login(&frank).await;
    let (first, second) = tokio::join!(
        app.post(
            "/api/friends/requests",
            Some(&erin_cookie),
            json!({ "user_id": frank }),
        ),
        app.post(
            "/api/friends/requests",
            Some(&frank_cookie),
            json!({ "user_id": erin }),
        ),
    );
    first.status(StatusCode::OK);
    second.status(StatusCode::OK);
    let mut statuses = vec![
        first.body["status"].as_str().unwrap().to_string(),
        second.body["status"].as_str().unwrap().to_string(),
    ];
    statuses.sort();
    assert_eq!(
        statuses,
        vec!["accepted".to_string(), "pending".to_string()]
    );
    let res = app
        .get(&format!("/api/friends/status/{frank}"), Some(&erin_cookie))
        .await;
    assert_eq!(res.body["status"], json!("friends"));
    let res = app
        .get(
            &format!("/api/user/follows/status/{frank}"),
            Some(&erin_cookie),
        )
        .await;
    assert_eq!(
        res.body,
        json!({ "following": true, "followed_by": true, "mutual": true })
    );
    assert_eq!(app.count_follow_rows(&erin, &frank).await, 2);

    app.cleanup().await;
}
