//! 帖子系统 API 集成测试（真实 PostgreSQL）。
//!
//! 需要设置 `LIGHTSTAR_TEST_DATABASE_URL`，未设置时自动跳过：
//! `LIGHTSTAR_TEST_DATABASE_URL=postgres://... cargo test post_tests:: -- --nocapture`
//!
//! 每个测试使用独立用户、独立板块与独立帖子，结束后清理自己创建的数据；
//! 不会删除迁移预置的板块、权限目录或真实账户。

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
    categories: Vec<String>,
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
            mail_settings_key: None,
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
            categories: Vec::new(),
        })
    }

    async fn create_user(&mut self, role: &str) -> String {
        let email = format!("post-test-{}@example.com", Uuid::new_v4());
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

    async fn audit_count(&self, target_id: &str, event: &str) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM audit_logs WHERE target_id = $1 AND event = $2")
            .bind(target_id)
            .bind(event)
            .fetch_one(self.db.pool())
            .await
            .unwrap()
    }

    async fn audit_details(&self, target_id: &str, event: &str) -> Vec<Value> {
        sqlx::query_scalar(
            "SELECT detail FROM audit_logs WHERE target_id = $1 AND event = $2 ORDER BY id ASC",
        )
        .bind(target_id)
        .bind(event)
        .fetch_all(self.db.pool())
        .await
        .unwrap()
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

    /// 清理测试创建的数据：审计（无外键）→ 帖子（级联评论）→ 板块 → 用户。
    async fn cleanup(&self) {
        if self.users.is_empty() && self.posts.is_empty() && self.categories.is_empty() {
            return;
        }
        let mut text_ids = self.users.clone();
        text_ids.extend(self.posts.iter().cloned());
        text_ids.extend(self.categories.iter().cloned());

        sqlx::query(
            "DELETE FROM audit_logs WHERE actor_id = ANY($1::text[]) OR target_id = ANY($1::text[])",
        )
        .bind(&text_ids)
        .execute(self.db.pool())
        .await
        .unwrap();
        if !self.users.is_empty() {
            sqlx::query("DELETE FROM posts WHERE author_id::text = ANY($1::text[])")
                .bind(&self.users)
                .execute(self.db.pool())
                .await
                .unwrap();
        }
        if !self.posts.is_empty() {
            sqlx::query("DELETE FROM posts WHERE id::text = ANY($1::text[])")
                .bind(&self.posts)
                .execute(self.db.pool())
                .await
                .unwrap();
        }
        if !self.categories.is_empty() {
            sqlx::query("DELETE FROM post_categories WHERE id::text = ANY($1::text[])")
                .bind(&self.categories)
                .execute(self.db.pool())
                .await
                .unwrap();
        }
        if !self.users.is_empty() {
            sqlx::query("DELETE FROM app_users WHERE id::text = ANY($1::text[])")
                .bind(&self.users)
                .execute(self.db.pool())
                .await
                .unwrap();
        }
    }
}

async fn create_post(
    app: &mut TestApp,
    cookie: &str,
    category_id: &str,
    title: &str,
    content: &str,
) -> String {
    let res = app
        .post(
            "/api/posts",
            Some(cookie),
            json!({ "category_id": category_id, "title": title, "content": content }),
        )
        .await;
    res.status(StatusCode::OK);
    let id = res.body["post"]["id"]
        .as_str()
        .expect("创建帖子响应缺少 id")
        .to_string();
    app.posts.push(id.clone());
    id
}

#[tokio::test]
async fn guest_can_read_published_but_hidden_and_deleted_are_404() {
    let Some(mut app) = TestApp::new().await else {
        return;
    };
    let author = app.create_user("user").await;
    let moderator = app.create_user("moderator").await;
    let other = app.create_user("user").await;
    let author_cookie = app.login(&author).await;
    let mod_cookie = app.login(&moderator).await;
    let other_cookie = app.login(&other).await;
    let guide = app.category_id("guide").await;

    // 游客可读启用板块，且所有 can_post 均为 false。
    let res = app.get("/api/post-categories", None).await;
    res.status(StatusCode::OK);
    let categories = res.body["categories"].as_array().unwrap();
    assert!(categories.iter().all(|c| c["can_post"] == json!(false)));
    assert!(categories.iter().any(|c| c["slug"] == json!("guide")));
    assert!(categories.iter().any(|c| {
        c["slug"] == json!("announcement") && c["required_permission"] == json!("post:announce")
    }));
    // 静态路由 /posts/mine 不能被 /posts/{id} 吞掉：游客访问应得到 401。
    let res = app.get("/api/posts/mine", None).await;
    res.status(StatusCode::UNAUTHORIZED);

    // 游客写操作需要登录。
    let res = app
        .post(
            "/api/posts",
            None,
            json!({ "category_id": guide, "title": "标题", "content": "正文" }),
        )
        .await;
    res.status(StatusCode::UNAUTHORIZED);
    assert_eq!(res.error_code(), "unauthorized");

    // 作者发帖：换行统一为 LF、标题去除首尾空白、Markdown 实时安全渲染。
    let res = app
        .post(
            "/api/posts",
            Some(&author_cookie),
            json!({
                "category_id": guide,
                "title": "  游客可读帖子  ",
                "content": "# 标题\r\n\r\n**正文** [链接](https://example.com)\r\n",
            }),
        )
        .await;
    res.status(StatusCode::OK);
    let post_id = res.body["post"]["id"].as_str().unwrap().to_string();
    app.posts.push(post_id.clone());
    assert_eq!(res.body["post"]["title"], json!("游客可读帖子"));
    assert_eq!(
        res.body["post"]["content"],
        json!("# 标题\n\n**正文** [链接](https://example.com)")
    );
    let html = res.body["post"]["content_html"].as_str().unwrap();
    assert!(html.contains("<h1>标题</h1>"));
    assert!(html.contains("rel=\"noopener noreferrer nofollow\""));
    assert_eq!(res.body["post"]["status"], json!("published"));
    assert_eq!(res.body["post"]["category"]["slug"], json!("guide"));
    assert_eq!(
        res.body["post"]["author"]["id"].as_str(),
        Some(author.as_str())
    );
    assert!(res.body["post"]["excerpt"]
        .as_str()
        .unwrap()
        .contains("标题"));
    assert_eq!(res.body["capabilities"]["can_edit"], json!(true));
    assert_eq!(res.body["capabilities"]["can_delete"], json!(true));
    assert_eq!(res.body["capabilities"]["can_moderate"], json!(false));
    assert_eq!(res.body["capabilities"]["can_comment"], json!(true));

    // 游客列表与详情可读，能力全部为 false。
    let res = app
        .get(&format!("/api/posts?category=guide&author={author}"), None)
        .await;
    res.status(StatusCode::OK);
    let posts = res.body["posts"].as_array().unwrap();
    assert_eq!(posts.len(), 1);
    assert_eq!(posts[0]["id"], json!(post_id));
    assert!(posts[0].get("content").is_none());
    assert_eq!(res.body["next_cursor"], Value::Null);

    let res = app.get(&format!("/api/posts/{post_id}"), None).await;
    res.status(StatusCode::OK);
    assert_eq!(
        res.body["capabilities"],
        json!({
            "can_edit": false,
            "can_delete": false,
            "can_moderate": false,
            "can_comment": false,
        })
    );
    let res = app
        .get(&format!("/api/posts/{post_id}/comments"), None)
        .await;
    res.status(StatusCode::OK);
    assert!(res.body["comments"].as_array().unwrap().is_empty());

    // 过期/无效 Cookie 仍按游客读取。
    let res = app
        .get(
            "/api/posts?limit=1",
            Some("lightstar_session=not-a-session"),
        )
        .await;
    res.status(StatusCode::OK);

    // 非法 UUID 返回 400，不存在返回 404。
    app.get("/api/posts/not-a-uuid", None)
        .await
        .status(StatusCode::BAD_REQUEST);
    app.get("/api/posts/00000000-0000-0000-0000-000000000000", None)
        .await
        .status(StatusCode::NOT_FOUND);

    // 版主隐藏：游客与无关用户 404；作者可见但不可编辑/评论；版主可见。
    let res = app
        .post(
            &format!("/api/posts/{post_id}/moderate"),
            Some(&mod_cookie),
            json!({ "action": "hide", "note": "测试隐藏" }),
        )
        .await;
    res.status(StatusCode::OK);
    app.get(&format!("/api/posts/{post_id}"), None)
        .await
        .status(StatusCode::NOT_FOUND);
    app.get(&format!("/api/posts/{post_id}/comments"), None)
        .await
        .status(StatusCode::NOT_FOUND);
    app.get(&format!("/api/posts/{post_id}"), Some(&other_cookie))
        .await
        .status(StatusCode::NOT_FOUND);
    let res = app
        .get(&format!("/api/posts?category=guide&author={author}"), None)
        .await;
    res.status(StatusCode::OK);
    assert!(res.body["posts"].as_array().unwrap().is_empty());

    let res = app
        .get(&format!("/api/posts/{post_id}"), Some(&author_cookie))
        .await;
    res.status(StatusCode::OK);
    assert_eq!(res.body["post"]["status"], json!("hidden"));
    assert_eq!(res.body["post"]["moderation_note"], json!("测试隐藏"));
    assert_eq!(res.body["capabilities"]["can_edit"], json!(false));
    assert_eq!(res.body["capabilities"]["can_delete"], json!(true));
    assert_eq!(res.body["capabilities"]["can_comment"], json!(false));

    let res = app
        .patch(
            &format!("/api/posts/{post_id}"),
            Some(&author_cookie),
            json!({ "title": "改标题" }),
        )
        .await;
    res.status(StatusCode::CONFLICT);
    let res = app
        .post(
            &format!("/api/posts/{post_id}/comments"),
            Some(&author_cookie),
            json!({ "content": "隐藏时不能评论" }),
        )
        .await;
    res.status(StatusCode::CONFLICT);

    let res = app
        .get(
            &format!("/api/admin/posts?author={author}&status=hidden"),
            Some(&mod_cookie),
        )
        .await;
    res.status(StatusCode::OK);
    assert_eq!(res.body["posts"].as_array().unwrap().len(), 1);
    app.get("/api/admin/posts", Some(&other_cookie))
        .await
        .status(StatusCode::FORBIDDEN);
    app.get("/api/admin/posts", None)
        .await
        .status(StatusCode::UNAUTHORIZED);

    // 恢复后可读；作者删除后对游客 404、版主仍可见并标记 deleted。
    let res = app
        .post(
            &format!("/api/posts/{post_id}/moderate"),
            Some(&mod_cookie),
            json!({ "action": "restore" }),
        )
        .await;
    res.status(StatusCode::OK);
    app.get(&format!("/api/posts/{post_id}"), None)
        .await
        .status(StatusCode::OK);
    app.delete(&format!("/api/posts/{post_id}"), Some(&author_cookie))
        .await
        .status(StatusCode::OK);
    app.get(&format!("/api/posts/{post_id}"), None)
        .await
        .status(StatusCode::NOT_FOUND);
    app.get(&format!("/api/posts/{post_id}/comments"), None)
        .await
        .status(StatusCode::NOT_FOUND);
    let res = app
        .get(&format!("/api/posts/{post_id}"), Some(&mod_cookie))
        .await;
    res.status(StatusCode::OK);
    assert_eq!(res.body["post"]["status"], json!("deleted"));
    assert!(res.body["post"]["deleted_at"].is_string());
    assert_eq!(res.body["capabilities"]["can_moderate"], json!(true));
    assert_eq!(res.body["capabilities"]["can_delete"], json!(false));

    let res = app
        .get(
            &format!("/api/admin/posts?author={author}&status=deleted"),
            Some(&mod_cookie),
        )
        .await;
    res.status(StatusCode::OK);
    assert_eq!(res.body["posts"].as_array().unwrap().len(), 1);

    app.cleanup().await;
}

#[tokio::test]
async fn permissions_announcement_and_deny_rules() {
    let Some(mut app) = TestApp::new().await else {
        return;
    };
    let user = app.create_user("user").await;
    let denied = app.create_user("user").await;
    let moderator = app.create_user("moderator").await;
    let user_cookie = app.login(&user).await;
    let denied_cookie = app.login(&denied).await;
    let mod_cookie = app.login(&moderator).await;
    let guide = app.category_id("guide").await;
    let announcement = app.category_id("announcement").await;

    // 板块 can_post：游客 false；普通用户公告 false/攻略 true；版主公告 true。
    let res = app.get("/api/post-categories", Some(&user_cookie)).await;
    res.status(StatusCode::OK);
    let find = |body: &Value, slug: &str| -> Value {
        body["categories"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["slug"] == json!(slug))
            .cloned()
            .unwrap()
    };
    assert_eq!(find(&res.body, "announcement")["can_post"], json!(false));
    assert_eq!(find(&res.body, "guide")["can_post"], json!(true));
    let res = app.get("/api/post-categories", Some(&mod_cookie)).await;
    res.status(StatusCode::OK);
    assert_eq!(find(&res.body, "announcement")["can_post"], json!(true));

    // 普通用户在公告板块发帖被拒绝（缺 post:announce）。
    let res = app
        .post(
            "/api/posts",
            Some(&user_cookie),
            json!({ "category_id": announcement, "title": "公告", "content": "正文" }),
        )
        .await;
    res.status(StatusCode::FORBIDDEN);
    assert_eq!(res.error_code(), "forbidden");
    assert!(res.body["error"]["message"]
        .as_str()
        .unwrap()
        .contains("post:announce"));

    // 普通用户可在普通板块发帖；版主可在公告板块发帖。
    create_post(&mut app, &user_cookie, &guide, "普通帖子", "正文").await;
    create_post(&mut app, &mod_cookie, &announcement, "公告帖子", "公告正文").await;

    // deny 回收 post:create：不能发帖、编辑、评论，板块 can_post 为 false，但仍可删自己的帖子。
    let second_post = create_post(&mut app, &user_cookie, &guide, "待删除帖子", "正文").await;
    app.deny(&user, "post:create").await;
    let res = app.get("/api/post-categories", Some(&user_cookie)).await;
    assert_eq!(find(&res.body, "guide")["can_post"], json!(false));
    app.post(
        "/api/posts",
        Some(&user_cookie),
        json!({ "category_id": guide, "title": "被禁言", "content": "正文" }),
    )
    .await
    .status(StatusCode::FORBIDDEN);
    app.patch(
        &format!("/api/posts/{second_post}"),
        Some(&user_cookie),
        json!({ "title": "改标题" }),
    )
    .await
    .status(StatusCode::FORBIDDEN);
    app.post(
        &format!("/api/posts/{second_post}/comments"),
        Some(&user_cookie),
        json!({ "content": "评论" }),
    )
    .await
    .status(StatusCode::FORBIDDEN);
    let res = app
        .get(&format!("/api/posts/{second_post}"), Some(&user_cookie))
        .await;
    res.status(StatusCode::OK);
    assert_eq!(res.body["capabilities"]["can_edit"], json!(false));
    assert_eq!(res.body["capabilities"]["can_comment"], json!(false));
    assert_eq!(res.body["capabilities"]["can_delete"], json!(true));
    app.delete(&format!("/api/posts/{second_post}"), Some(&user_cookie))
        .await
        .status(StatusCode::OK);

    // 被 deny post:create 的另一个账户同样无法发帖。
    app.deny(&denied, "post:create").await;
    app.post(
        "/api/posts",
        Some(&denied_cookie),
        json!({ "category_id": guide, "title": "被禁言", "content": "正文" }),
    )
    .await
    .status(StatusCode::FORBIDDEN);

    app.cleanup().await;
}

#[tokio::test]
async fn moderation_actions_audit_idempotency_and_conflicts() {
    let Some(mut app) = TestApp::new().await else {
        return;
    };
    let author = app.create_user("user").await;
    let moderator = app.create_user("moderator").await;
    let stranger = app.create_user("user").await;
    let author_cookie = app.login(&author).await;
    let mod_cookie = app.login(&moderator).await;
    let stranger_cookie = app.login(&stranger).await;
    let guide = app.category_id("guide").await;

    let post_id = create_post(&mut app, &author_cookie, &guide, "待管理帖子", "正文").await;

    // 权限与参数校验。
    app.post(
        &format!("/api/posts/{post_id}/moderate"),
        Some(&stranger_cookie),
        json!({ "action": "pin" }),
    )
    .await
    .status(StatusCode::FORBIDDEN);
    app.post(
        &format!("/api/posts/{post_id}/moderate"),
        None,
        json!({ "action": "pin" }),
    )
    .await
    .status(StatusCode::UNAUTHORIZED);
    app.post(
        &format!("/api/posts/{post_id}/moderate"),
        Some(&mod_cookie),
        json!({ "action": "bogus" }),
    )
    .await
    .status(StatusCode::BAD_REQUEST);
    app.post(
        "/api/posts/not-a-uuid/moderate",
        Some(&mod_cookie),
        json!({ "action": "pin" }),
    )
    .await
    .status(StatusCode::BAD_REQUEST);

    // 置顶：生效一次，重复操作幂等且不重复审计。
    app.post(
        &format!("/api/posts/{post_id}/moderate"),
        Some(&mod_cookie),
        json!({ "action": "pin" }),
    )
    .await
    .status(StatusCode::OK);
    let res = app.get(&format!("/api/posts/{post_id}"), None).await;
    res.status(StatusCode::OK);
    assert_eq!(res.body["post"]["pinned"], json!(true));
    assert_eq!(
        app.audit_count(&post_id, repo::AUDIT_POST_MODERATED).await,
        1
    );
    app.post(
        &format!("/api/posts/{post_id}/moderate"),
        Some(&mod_cookie),
        json!({ "action": "pin" }),
    )
    .await
    .status(StatusCode::OK);
    assert_eq!(
        app.audit_count(&post_id, repo::AUDIT_POST_MODERATED).await,
        1
    );

    // 精华与取消精华。
    app.post(
        &format!("/api/posts/{post_id}/moderate"),
        Some(&mod_cookie),
        json!({ "action": "feature" }),
    )
    .await
    .status(StatusCode::OK);
    assert_eq!(
        app.audit_count(&post_id, repo::AUDIT_POST_MODERATED).await,
        2
    );
    app.post(
        &format!("/api/posts/{post_id}/moderate"),
        Some(&mod_cookie),
        json!({ "action": "unfeature" }),
    )
    .await
    .status(StatusCode::OK);
    assert_eq!(
        app.audit_count(&post_id, repo::AUDIT_POST_MODERATED).await,
        3
    );

    // 锁定评论后作者不能评论；解锁后恢复。
    app.post(
        &format!("/api/posts/{post_id}/moderate"),
        Some(&mod_cookie),
        json!({ "action": "lock" }),
    )
    .await
    .status(StatusCode::OK);
    let res = app
        .post(
            &format!("/api/posts/{post_id}/comments"),
            Some(&author_cookie),
            json!({ "content": "锁定期间评论" }),
        )
        .await;
    res.status(StatusCode::CONFLICT);
    assert_eq!(res.error_code(), "conflict");
    app.post(
        &format!("/api/posts/{post_id}/moderate"),
        Some(&mod_cookie),
        json!({ "action": "unlock" }),
    )
    .await
    .status(StatusCode::OK);
    app.post(
        &format!("/api/posts/{post_id}/comments"),
        Some(&author_cookie),
        json!({ "content": "解锁后评论" }),
    )
    .await
    .status(StatusCode::OK);

    // 隐藏：处理说明超过 200 字符拒绝；合法说明写入且重复隐藏幂等。
    let long_note = "说".repeat(201);
    app.post(
        &format!("/api/posts/{post_id}/moderate"),
        Some(&mod_cookie),
        json!({ "action": "hide", "note": long_note }),
    )
    .await
    .status(StatusCode::BAD_REQUEST);
    app.post(
        &format!("/api/posts/{post_id}/moderate"),
        Some(&mod_cookie),
        json!({ "action": "hide", "note": "  违规内容  " }),
    )
    .await
    .status(StatusCode::OK);
    let before_hide_audit = app.audit_count(&post_id, repo::AUDIT_POST_MODERATED).await;
    app.post(
        &format!("/api/posts/{post_id}/moderate"),
        Some(&mod_cookie),
        json!({ "action": "hide", "note": "再次隐藏" }),
    )
    .await
    .status(StatusCode::OK);
    assert_eq!(
        app.audit_count(&post_id, repo::AUDIT_POST_MODERATED).await,
        before_hide_audit
    );
    // 隐藏状态下不能锁定/解锁。
    app.post(
        &format!("/api/posts/{post_id}/moderate"),
        Some(&mod_cookie),
        json!({ "action": "lock" }),
    )
    .await
    .status(StatusCode::CONFLICT);

    // 版主删除隐藏帖子（审计 by=moderator）；重复删除与对已删除帖子做其它操作冲突。
    app.delete(&format!("/api/posts/{post_id}"), Some(&mod_cookie))
        .await
        .status(StatusCode::OK);
    assert_eq!(app.audit_count(&post_id, repo::AUDIT_POST_DELETED).await, 1);
    let details = app.audit_details(&post_id, repo::AUDIT_POST_DELETED).await;
    assert_eq!(details[0]["by"], json!("moderator"));
    app.delete(&format!("/api/posts/{post_id}"), Some(&mod_cookie))
        .await
        .status(StatusCode::CONFLICT);
    for action in [
        "pin",
        "unpin",
        "feature",
        "unfeature",
        "lock",
        "unlock",
        "hide",
    ] {
        app.post(
            &format!("/api/posts/{post_id}/moderate"),
            Some(&mod_cookie),
            json!({ "action": action }),
        )
        .await
        .status(StatusCode::CONFLICT);
    }

    // 恢复已删除帖子：清空 deleted_at 与处理说明；对已发布帖子再次恢复返回 409。
    app.post(
        &format!("/api/posts/{post_id}/moderate"),
        Some(&mod_cookie),
        json!({ "action": "restore" }),
    )
    .await
    .status(StatusCode::OK);
    let res = app
        .get(&format!("/api/posts/{post_id}"), Some(&mod_cookie))
        .await;
    res.status(StatusCode::OK);
    assert_eq!(res.body["post"]["status"], json!("published"));
    assert_eq!(res.body["post"]["deleted_at"], Value::Null);
    assert_eq!(res.body["post"]["moderation_note"], Value::Null);
    app.post(
        &format!("/api/posts/{post_id}/moderate"),
        Some(&mod_cookie),
        json!({ "action": "restore" }),
    )
    .await
    .status(StatusCode::CONFLICT);

    // 作者删除自己的帖子：审计 by=author；他人不能删除。
    let author_post = create_post(&mut app, &author_cookie, &guide, "作者删除", "正文").await;
    app.delete(&format!("/api/posts/{author_post}"), Some(&stranger_cookie))
        .await
        .status(StatusCode::FORBIDDEN);
    app.delete(&format!("/api/posts/{author_post}"), Some(&author_cookie))
        .await
        .status(StatusCode::OK);
    let details = app
        .audit_details(&author_post, repo::AUDIT_POST_DELETED)
        .await;
    assert_eq!(details.len(), 1);
    assert_eq!(details[0]["by"], json!("author"));

    app.cleanup().await;
}

#[tokio::test]
async fn comments_public_read_moderation_and_author_delete() {
    let Some(mut app) = TestApp::new().await else {
        return;
    };
    let author = app.create_user("user").await;
    let commenter = app.create_user("user").await;
    let other = app.create_user("user").await;
    let moderator = app.create_user("moderator").await;
    let author_cookie = app.login(&author).await;
    let commenter_cookie = app.login(&commenter).await;
    let other_cookie = app.login(&other).await;
    let mod_cookie = app.login(&moderator).await;
    let guide = app.category_id("guide").await;
    let post_id = create_post(&mut app, &author_cookie, &guide, "评论测试", "正文").await;

    // 游客与参数校验。
    app.post(
        &format!("/api/posts/{post_id}/comments"),
        None,
        json!({ "content": "游客评论" }),
    )
    .await
    .status(StatusCode::UNAUTHORIZED);
    app.post(
        &format!("/api/posts/{post_id}/comments"),
        Some(&commenter_cookie),
        json!({ "content": "   " }),
    )
    .await
    .status(StatusCode::BAD_REQUEST);
    app.post(
        &format!("/api/posts/{post_id}/comments"),
        Some(&commenter_cookie),
        json!({ "content": "星".repeat(2001) }),
    )
    .await
    .status(StatusCode::BAD_REQUEST);
    app.post(
        &format!("/api/posts/{post_id}/comments"),
        Some(&commenter_cookie),
        json!({ "content": "含\0空字符" }),
    )
    .await
    .status(StatusCode::BAD_REQUEST);
    app.post(
        "/api/posts/not-a-uuid/comments",
        Some(&commenter_cookie),
        json!({ "content": "正文" }),
    )
    .await
    .status(StatusCode::BAD_REQUEST);

    // 发评论：纯文本规范化（换行统一 LF），详情评论数同步。
    let res = app
        .post(
            &format!("/api/posts/{post_id}/comments"),
            Some(&commenter_cookie),
            json!({ "content": "  第一条评论\r\n第二行  " }),
        )
        .await;
    res.status(StatusCode::OK);
    let comment_id = res.body["comment"]["id"].as_str().unwrap().to_string();
    assert_eq!(res.body["comment"]["content"], json!("第一条评论\n第二行"));
    assert_eq!(res.body["comment"]["status"], json!("published"));
    assert_eq!(res.body["comment"]["author"]["id"], json!(commenter));
    assert_eq!(res.body["comment"]["can_delete"], json!(true));
    assert_eq!(res.body["comment"]["can_moderate"], json!(false));

    let res = app.get(&format!("/api/posts/{post_id}"), None).await;
    res.status(StatusCode::OK);
    assert_eq!(res.body["post"]["comment_count"], json!(1));
    let res = app
        .get(&format!("/api/posts/{post_id}/comments"), None)
        .await;
    res.status(StatusCode::OK);
    assert_eq!(res.body["comments"].as_array().unwrap().len(), 1);
    assert_eq!(res.body["comments"][0]["id"], json!(comment_id));

    // 作者删除自己的评论：游客列表不再出现，版主列表仍能看到 deleted；不写审计。
    app.delete(
        &format!("/api/posts/{post_id}/comments/{comment_id}"),
        Some(&commenter_cookie),
    )
    .await
    .status(StatusCode::OK);
    let res = app
        .get(&format!("/api/posts/{post_id}/comments"), None)
        .await;
    res.status(StatusCode::OK);
    assert!(res.body["comments"].as_array().unwrap().is_empty());
    let res = app
        .get(&format!("/api/posts/{post_id}/comments"), Some(&mod_cookie))
        .await;
    res.status(StatusCode::OK);
    let list = res.body["comments"].as_array().unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0]["status"], json!("deleted"));
    assert_eq!(list[0]["can_moderate"], json!(true));
    assert_eq!(
        app.audit_count(&comment_id, repo::AUDIT_POST_COMMENT_MODERATED)
            .await,
        0
    );

    // 版主隐藏/恢复他人评论：幂等不重复审计，状态冲突返回 409。
    let res = app
        .post(
            &format!("/api/posts/{post_id}/comments"),
            Some(&other_cookie),
            json!({ "content": "版主管理的评论" }),
        )
        .await;
    res.status(StatusCode::OK);
    let second_id = res.body["comment"]["id"].as_str().unwrap().to_string();

    app.post(
        &format!("/api/posts/{post_id}/comments/{second_id}/moderate"),
        Some(&other_cookie),
        json!({ "action": "hide" }),
    )
    .await
    .status(StatusCode::FORBIDDEN);
    app.post(
        &format!("/api/posts/{post_id}/comments/{second_id}/moderate"),
        Some(&mod_cookie),
        json!({ "action": "hide" }),
    )
    .await
    .status(StatusCode::OK);
    app.post(
        &format!("/api/posts/{post_id}/comments/{second_id}/moderate"),
        Some(&mod_cookie),
        json!({ "action": "hide" }),
    )
    .await
    .status(StatusCode::OK);
    assert_eq!(
        app.audit_count(&second_id, repo::AUDIT_POST_COMMENT_MODERATED)
            .await,
        1
    );
    // 普通用户与游客看不到被隐藏评论。
    let res = app
        .get(&format!("/api/posts/{post_id}/comments"), None)
        .await;
    res.status(StatusCode::OK);
    assert!(res.body["comments"].as_array().unwrap().is_empty());
    let res = app
        .get(
            &format!("/api/posts/{post_id}/comments"),
            Some(&commenter_cookie),
        )
        .await;
    res.status(StatusCode::OK);
    assert!(res.body["comments"].as_array().unwrap().is_empty());

    app.post(
        &format!("/api/posts/{post_id}/comments/{second_id}/moderate"),
        Some(&mod_cookie),
        json!({ "action": "restore" }),
    )
    .await
    .status(StatusCode::OK);
    assert_eq!(
        app.audit_count(&second_id, repo::AUDIT_POST_COMMENT_MODERATED)
            .await,
        2
    );
    app.post(
        &format!("/api/posts/{post_id}/comments/{second_id}/moderate"),
        Some(&mod_cookie),
        json!({ "action": "restore" }),
    )
    .await
    .status(StatusCode::CONFLICT);

    // 版主删除评论写审计；重复删除或隐藏已删除评论返回 409。
    app.delete(
        &format!("/api/posts/{post_id}/comments/{second_id}"),
        Some(&mod_cookie),
    )
    .await
    .status(StatusCode::OK);
    let details = app
        .audit_details(&second_id, repo::AUDIT_POST_COMMENT_MODERATED)
        .await;
    assert_eq!(details.len(), 3);
    assert_eq!(details[2]["action"], json!("delete"));
    app.delete(
        &format!("/api/posts/{post_id}/comments/{second_id}"),
        Some(&mod_cookie),
    )
    .await
    .status(StatusCode::CONFLICT);
    app.post(
        &format!("/api/posts/{post_id}/comments/{second_id}/moderate"),
        Some(&mod_cookie),
        json!({ "action": "hide" }),
    )
    .await
    .status(StatusCode::CONFLICT);

    // 他人删除评论：普通用户 404（不泄露隐藏/他人评论存在性），非法 UUID 400，不存在 404。
    app.delete(
        &format!("/api/posts/{post_id}/comments/{second_id}"),
        Some(&other_cookie),
    )
    .await
    .status(StatusCode::NOT_FOUND);
    app.delete(
        &format!("/api/posts/{post_id}/comments/not-a-uuid"),
        Some(&other_cookie),
    )
    .await
    .status(StatusCode::BAD_REQUEST);
    app.delete(
        &format!("/api/posts/{post_id}/comments/00000000-0000-0000-0000-000000000000"),
        Some(&other_cookie),
    )
    .await
    .status(StatusCode::NOT_FOUND);
    app.post(
        &format!("/api/posts/{post_id}/comments/{second_id}/moderate"),
        Some(&mod_cookie),
        json!({ "action": "bogus" }),
    )
    .await
    .status(StatusCode::BAD_REQUEST);

    // last_activity_at 随评论刷新，sort=active 把有新评论的帖子排前。
    let older_post = create_post(&mut app, &author_cookie, &guide, "旧帖新评论", "正文").await;
    let newer_post = create_post(&mut app, &author_cookie, &guide, "新帖", "正文").await;
    sqlx::query("UPDATE posts SET last_activity_at = now() - interval '1 hour' WHERE id IN ($1::uuid, $2::uuid)")
        .bind(&older_post)
        .bind(&newer_post)
        .execute(app.db.pool())
        .await
        .unwrap();
    // 直接设置后，给 older_post 评论以刷新其活动时间。
    let res = app
        .post(
            &format!("/api/posts/{older_post}/comments"),
            Some(&commenter_cookie),
            json!({ "content": "顶起旧帖" }),
        )
        .await;
    res.status(StatusCode::OK);
    let res = app
        .get(
            &format!("/api/posts?author={author}&sort=active&limit=50"),
            None,
        )
        .await;
    res.status(StatusCode::OK);
    let ids: Vec<&str> = res.body["posts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_str().unwrap())
        .collect();
    let older_index = ids.iter().position(|id| *id == older_post).unwrap();
    let newer_index = ids.iter().position(|id| *id == newer_post).unwrap();
    assert!(older_index < newer_index, "有评论的帖子应排在前面: {ids:?}");

    app.cleanup().await;
}

#[tokio::test]
async fn account_deletion_keeps_posts_and_comments_anonymized() {
    let Some(mut app) = TestApp::new().await else {
        return;
    };
    let author = app.create_user("user").await;
    let commenter = app.create_user("user").await;
    let moderator = app.create_user("moderator").await;
    let author_cookie = app.login(&author).await;
    let commenter_cookie = app.login(&commenter).await;
    let mod_cookie = app.login(&moderator).await;
    let guide = app.category_id("guide").await;

    let post_id = create_post(&mut app, &author_cookie, &guide, "匿名保留帖子", "正文").await;
    let res = app
        .post(
            &format!("/api/posts/{post_id}/comments"),
            Some(&commenter_cookie),
            json!({ "content": "注销后保留评论" }),
        )
        .await;
    res.status(StatusCode::OK);
    let comment_id = res.body["comment"]["id"].as_str().unwrap().to_string();
    let res = app
        .post(
            &format!("/api/posts/{post_id}/comments"),
            Some(&author_cookie),
            json!({ "content": "作者自己的评论" }),
        )
        .await;
    res.status(StatusCode::OK);

    assert!(repo::delete_user(&app.db, &author).await.unwrap());
    assert!(repo::delete_user(&app.db, &commenter).await.unwrap());

    // 游客仍能读帖子和评论，作者显示「已注销用户」且 id 为 null。
    let res = app.get(&format!("/api/posts/{post_id}"), None).await;
    res.status(StatusCode::OK);
    assert_eq!(res.body["post"]["title"], json!("匿名保留帖子"));
    assert_eq!(res.body["post"]["content"], json!("正文"));
    assert_eq!(res.body["post"]["author"]["id"], Value::Null);
    assert_eq!(
        res.body["post"]["author"]["display_name"],
        json!("已注销用户")
    );
    assert_eq!(res.body["capabilities"]["can_edit"], json!(false));
    assert_eq!(res.body["capabilities"]["can_delete"], json!(false));

    let res = app
        .get(&format!("/api/posts/{post_id}/comments"), None)
        .await;
    res.status(StatusCode::OK);
    let comments = res.body["comments"].as_array().unwrap();
    assert_eq!(comments.len(), 2);
    let other_comment = comments
        .iter()
        .find(|c| c["id"] == json!(comment_id))
        .unwrap();
    assert_eq!(other_comment["content"], json!("注销后保留评论"));
    assert_eq!(other_comment["author"]["id"], Value::Null);
    assert_eq!(other_comment["author"]["display_name"], json!("已注销用户"));
    assert!(comments
        .iter()
        .all(|c| c["author"]["display_name"] == json!("已注销用户")));
    assert!(comments.iter().all(|c| c["can_delete"] == json!(false)));

    // 版主仍可管理无主帖子与评论。
    let res = app
        .get(&format!("/api/posts/{post_id}"), Some(&mod_cookie))
        .await;
    res.status(StatusCode::OK);
    assert_eq!(res.body["capabilities"]["can_moderate"], json!(true));
    assert_eq!(res.body["capabilities"]["can_delete"], json!(true));
    app.delete(&format!("/api/posts/{post_id}"), Some(&mod_cookie))
        .await
        .status(StatusCode::OK);

    app.cleanup().await;
}

#[tokio::test]
async fn category_management_and_slug_immutability() {
    let Some(mut app) = TestApp::new().await else {
        return;
    };
    let admin = app.create_user("admin").await;
    let moderator = app.create_user("moderator").await;
    let user = app.create_user("user").await;
    let admin_cookie = app.login(&admin).await;
    let mod_cookie = app.login(&moderator).await;
    let user_cookie = app.login(&user).await;
    let guide = app.category_id("guide").await;

    // 普通用户不能管理板块。
    app.get("/api/admin/post-categories", Some(&user_cookie))
        .await
        .status(StatusCode::FORBIDDEN);
    app.post(
        "/api/admin/post-categories",
        Some(&user_cookie),
        json!({ "slug": "nope", "name": "无权限" }),
    )
    .await
    .status(StatusCode::FORBIDDEN);

    let res = app
        .get("/api/admin/post-categories", Some(&admin_cookie))
        .await;
    res.status(StatusCode::OK);
    assert!(res.body["categories"]
        .as_array()
        .unwrap()
        .iter()
        .any(|c| c["slug"] == json!("announcement")));

    // 参数校验。
    for bad in [
        json!({ "slug": "Bad_Slug", "name": "非法标识" }),
        json!({ "slug": "ok-slug", "name": "星".repeat(31) }),
        json!({ "slug": "ok-slug", "name": "合法名称", "required_permission": "ghost:perm" }),
    ] {
        app.post("/api/admin/post-categories", Some(&admin_cookie), bad)
            .await
            .status(StatusCode::BAD_REQUEST);
    }

    let suffix = Uuid::new_v4().simple().to_string();
    let slug = format!("test-{}", &suffix[..10]);
    let res = app
        .post(
            "/api/admin/post-categories",
            Some(&admin_cookie),
            json!({
                "slug": slug,
                "name": "测试板块",
                "description": "  板块说明  ",
                "icon": "🧪",
                "required_permission": "post:announce",
                "sort_order": 5,
            }),
        )
        .await;
    res.status(StatusCode::OK);
    let category_id = res.body["category"]["id"].as_str().unwrap().to_string();
    app.categories.push(category_id.clone());
    assert_eq!(res.body["category"]["slug"], json!(slug));
    assert_eq!(res.body["category"]["description"], json!("板块说明"));
    assert_eq!(
        res.body["category"]["required_permission"],
        json!("post:announce")
    );
    assert_eq!(res.body["category"]["can_post"], json!(true));

    // 重复 slug 冲突，slug 创建后不可修改。
    app.post(
        "/api/admin/post-categories",
        Some(&admin_cookie),
        json!({ "slug": slug, "name": "重复板块" }),
    )
    .await
    .status(StatusCode::CONFLICT);
    app.patch(
        &format!("/api/admin/post-categories/{category_id}"),
        Some(&admin_cookie),
        json!({ "slug": "another-slug" }),
    )
    .await
    .status(StatusCode::BAD_REQUEST);
    app.patch(
        &format!("/api/admin/post-categories/{category_id}"),
        Some(&admin_cookie),
        json!({}),
    )
    .await
    .status(StatusCode::BAD_REQUEST);
    app.patch(
        "/api/admin/post-categories/not-a-uuid",
        Some(&admin_cookie),
        json!({ "name": "改名" }),
    )
    .await
    .status(StatusCode::BAD_REQUEST);

    // 公告型板块：普通用户不能发帖/迁入，版主可以。
    app.post(
        "/api/posts",
        Some(&user_cookie),
        json!({ "category_id": category_id, "title": "无权限发帖", "content": "正文" }),
    )
    .await
    .status(StatusCode::FORBIDDEN);
    let moderator_post = create_post(&mut app, &mod_cookie, &category_id, "版主发帖", "正文").await;
    let user_post = create_post(&mut app, &user_cookie, &guide, "普通帖子", "正文").await;
    app.patch(
        &format!("/api/posts/{user_post}"),
        Some(&user_cookie),
        json!({ "category_id": category_id }),
    )
    .await
    .status(StatusCode::FORBIDDEN);

    // 清空 required_permission（null）后普通用户可发帖与迁入。
    let res = app
        .patch(
            &format!("/api/admin/post-categories/{category_id}"),
            Some(&admin_cookie),
            json!({ "name": "改名板块", "required_permission": null }),
        )
        .await;
    res.status(StatusCode::OK);
    assert_eq!(res.body["category"]["name"], json!("改名板块"));
    assert_eq!(res.body["category"]["required_permission"], Value::Null);
    app.patch(
        &format!("/api/posts/{user_post}"),
        Some(&user_cookie),
        json!({ "category_id": category_id }),
    )
    .await
    .status(StatusCode::OK);
    create_post(&mut app, &user_cookie, &category_id, "普通用户新帖", "正文").await;

    // 停用板块：从公开列表消失、管理端可见且 can_post=false；不能新发或迁入，旧帖仍公开可读。
    let res = app
        .patch(
            &format!("/api/admin/post-categories/{category_id}"),
            Some(&admin_cookie),
            json!({ "is_active": false }),
        )
        .await;
    res.status(StatusCode::OK);
    let res = app.get("/api/post-categories", None).await;
    res.status(StatusCode::OK);
    assert!(!res.body["categories"]
        .as_array()
        .unwrap()
        .iter()
        .any(|c| c["slug"] == json!(slug)));
    let res = app
        .get("/api/admin/post-categories", Some(&admin_cookie))
        .await;
    let disabled = res.body["categories"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == json!(category_id))
        .unwrap()
        .clone();
    assert_eq!(disabled["is_active"], json!(false));
    assert_eq!(disabled["can_post"], json!(false));
    app.post(
        "/api/posts",
        Some(&user_cookie),
        json!({ "category_id": category_id, "title": "停用板块发帖", "content": "正文" }),
    )
    .await
    .status(StatusCode::BAD_REQUEST);
    let another_post = create_post(&mut app, &user_cookie, &guide, "待迁入", "正文").await;
    app.patch(
        &format!("/api/posts/{another_post}"),
        Some(&user_cookie),
        json!({ "category_id": category_id }),
    )
    .await
    .status(StatusCode::BAD_REQUEST);
    app.get(&format!("/api/posts/{moderator_post}"), None)
        .await
        .status(StatusCode::OK);

    // 板块管理审计：创建 + 两次有效修改。
    let count = app
        .audit_count(&category_id, repo::AUDIT_POST_CATEGORY_MANAGED)
        .await;
    assert_eq!(count, 3);
    let details = app
        .audit_details(&category_id, repo::AUDIT_POST_CATEGORY_MANAGED)
        .await;
    assert_eq!(details[0]["action"], json!("created"));
    assert_eq!(details[1]["action"], json!("updated"));

    app.cleanup().await;
}

#[tokio::test]
async fn write_rate_limit_validation_and_body_limit() {
    let Some(mut app) = TestApp::new().await else {
        return;
    };
    let author = app.create_user("user").await;
    let commenter = app.create_user("user").await;
    let author_cookie = app.login(&author).await;
    let commenter_cookie = app.login(&commenter).await;
    let guide = app.category_id("guide").await;

    // 输入校验：空标题 / 超长标题 / 超长正文 / NUL 均 400，且不消耗发帖配额。
    for bad in [
        json!({ "category_id": guide, "title": "   ", "content": "正文" }),
        json!({ "category_id": guide, "title": "星".repeat(121), "content": "正文" }),
        json!({ "category_id": guide, "title": "标题", "content": "星".repeat(50_001) }),
        json!({ "category_id": guide, "title": "标题\0", "content": "正文" }),
        json!({ "category_id": "00000000-0000-0000-0000-000000000000", "title": "标题", "content": "正文" }),
    ] {
        app.post("/api/posts", Some(&author_cookie), bad)
            .await
            .status(StatusCode::BAD_REQUEST);
    }

    // 请求体超过 512 KiB 时由 DefaultBodyLimit 拒绝。
    let huge = serde_json::to_vec(&json!({
        "category_id": guide,
        "title": "大请求体",
        "content": "a".repeat(600 * 1024),
    }))
    .unwrap();
    let res = app
        .send_raw(Method::POST, "/api/posts", Some(&author_cookie), Some(huge))
        .await;
    res.status(StatusCode::PAYLOAD_TOO_LARGE);

    // 10 分钟内最多 5 篇：前 5 次成功，第 6 次 429 + Retry-After。
    let mut first_post = None;
    for index in 0..5 {
        let id = create_post(
            &mut app,
            &author_cookie,
            &guide,
            &format!("限流帖子 {index}"),
            "正文",
        )
        .await;
        if first_post.is_none() {
            first_post = Some(id);
        }
    }
    let res = app
        .post(
            "/api/posts",
            Some(&author_cookie),
            json!({ "category_id": guide, "title": "第六篇", "content": "正文" }),
        )
        .await;
    res.status(StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(res.error_code(), "rate_limited");
    let retry_after: u64 = res
        .headers
        .get(header::RETRY_AFTER)
        .expect("429 响应必须包含 Retry-After")
        .to_str()
        .unwrap()
        .parse()
        .unwrap();
    assert!((1..=600).contains(&retry_after));

    // 评论 1 分钟最多 10 条；第 11 条 429 + Retry-After（≤ 60 秒）；其他用户不受影响。
    let post_id = first_post.unwrap();
    for index in 0..10 {
        app.post(
            &format!("/api/posts/{post_id}/comments"),
            Some(&commenter_cookie),
            json!({ "content": format!("限流评论 {index}") }),
        )
        .await
        .status(StatusCode::OK);
    }
    let res = app
        .post(
            &format!("/api/posts/{post_id}/comments"),
            Some(&commenter_cookie),
            json!({ "content": "第十一条" }),
        )
        .await;
    res.status(StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(res.error_code(), "rate_limited");
    let retry_after: u64 = res
        .headers
        .get(header::RETRY_AFTER)
        .expect("429 响应必须包含 Retry-After")
        .to_str()
        .unwrap()
        .parse()
        .unwrap();
    assert!((1..=60).contains(&retry_after));

    app.post(
        &format!("/api/posts/{post_id}/comments"),
        Some(&author_cookie),
        json!({ "content": "另一个用户仍可评论" }),
    )
    .await
    .status(StatusCode::OK);

    app.cleanup().await;
}

#[tokio::test]
async fn cursor_pagination_filters_and_mine() {
    let Some(mut app) = TestApp::new().await else {
        return;
    };
    let author = app.create_user("user").await;
    let moderator = app.create_user("moderator").await;
    let author_cookie = app.login(&author).await;
    let mod_cookie = app.login(&moderator).await;
    let guide = app.category_id("guide").await;

    let p1 = create_post(&mut app, &author_cookie, &guide, "帖子一", "正文一").await;
    let p2 = create_post(&mut app, &author_cookie, &guide, "帖子二", "正文二").await;
    let p3 = create_post(&mut app, &author_cookie, &guide, "帖子三", "正文三").await;
    let p4 = create_post(&mut app, &author_cookie, &guide, "帖子四", "正文四").await;

    // 固定创建时间，避免依赖请求耗时：p1 最旧、p4 最新。
    for (id, minutes_ago) in [(&p1, 4), (&p2, 3), (&p3, 2), (&p4, 1)] {
        sqlx::query(
            "UPDATE posts SET created_at = now() - make_interval(mins => $2) WHERE id = $1::uuid",
        )
        .bind(id)
        .bind(minutes_ago)
        .execute(app.db.pool())
        .await
        .unwrap();
    }

    // 置顶最旧的 p1：最新排序应为 [p1, p4, p3, p2]，游标分页跨页无重复。
    app.post(
        &format!("/api/posts/{p1}/moderate"),
        Some(&mod_cookie),
        json!({ "action": "pin" }),
    )
    .await
    .status(StatusCode::OK);
    let expected_latest = [p1.clone(), p4.clone(), p3.clone(), p2.clone()];
    let mut collected = Vec::new();
    let mut cursor: Option<String> = None;
    for page in 0..2 {
        let uri = match &cursor {
            Some(cursor) => {
                format!("/api/posts?author={author}&limit=2&cursor={cursor}")
            }
            None => format!("/api/posts?author={author}&limit=2"),
        };
        let res = app.get(&uri, None).await;
        res.status(StatusCode::OK);
        let posts = res.body["posts"].as_array().unwrap();
        assert_eq!(posts.len(), 2, "第 {} 页应返回 2 条", page + 1);
        collected.extend(posts.iter().map(|p| p["id"].as_str().unwrap().to_string()));
        if page == 0 {
            cursor = res.body["next_cursor"].as_str().map(str::to_string);
            assert!(cursor.is_some());
        } else {
            assert_eq!(res.body["next_cursor"], Value::Null);
        }
    }
    assert_eq!(collected, expected_latest);

    // 取消置顶后按活动时间排序：p2 最新、p1 最旧。
    app.post(
        &format!("/api/posts/{p1}/moderate"),
        Some(&mod_cookie),
        json!({ "action": "unpin" }),
    )
    .await
    .status(StatusCode::OK);
    for (id, minutes_ago) in [(&p2, 0), (&p3, 1), (&p4, 2), (&p1, 3)] {
        sqlx::query(
            "UPDATE posts SET last_activity_at = now() - make_interval(mins => $2) WHERE id = $1::uuid",
        )
        .bind(id)
        .bind(minutes_ago)
        .execute(app.db.pool())
        .await
        .unwrap();
    }
    let res = app
        .get(
            &format!("/api/posts?author={author}&sort=active&limit=2"),
            None,
        )
        .await;
    res.status(StatusCode::OK);
    let first_ids: Vec<&str> = res.body["posts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_str().unwrap())
        .collect();
    assert_eq!(first_ids, vec![p2.as_str(), p3.as_str()]);
    let cursor = res.body["next_cursor"].as_str().unwrap();
    let res = app
        .get(
            &format!("/api/posts?author={author}&sort=active&limit=2&cursor={cursor}"),
            None,
        )
        .await;
    res.status(StatusCode::OK);
    let second_ids: Vec<&str> = res.body["posts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_str().unwrap())
        .collect();
    assert_eq!(second_ids, vec![p4.as_str(), p1.as_str()]);
    assert_eq!(res.body["next_cursor"], Value::Null);

    // 过滤与参数校验。
    let res = app
        .get(&format!("/api/posts?author={author}&category=chat"), None)
        .await;
    res.status(StatusCode::OK);
    assert!(res.body["posts"].as_array().unwrap().is_empty());
    app.get("/api/posts?author=not-a-uuid", None)
        .await
        .status(StatusCode::BAD_REQUEST);
    app.get("/api/posts?sort=hot", None)
        .await
        .status(StatusCode::BAD_REQUEST);
    app.get("/api/posts?limit=0", None)
        .await
        .status(StatusCode::BAD_REQUEST);
    app.get("/api/posts?limit=abc", None)
        .await
        .status(StatusCode::BAD_REQUEST);
    app.get("/api/posts?cursor=bad-cursor", None)
        .await
        .status(StatusCode::BAD_REQUEST);
    app.get("/api/admin/posts?status=archived", Some(&mod_cookie))
        .await
        .status(StatusCode::BAD_REQUEST);

    // /mine 含已发布与已隐藏，不含已删除。
    app.post(
        &format!("/api/posts/{p4}/moderate"),
        Some(&mod_cookie),
        json!({ "action": "hide", "note": "隐藏" }),
    )
    .await
    .status(StatusCode::OK);
    let res = app
        .get(
            &format!("/api/posts/mine?limit=50&sort=latest&author={author}"),
            Some(&author_cookie),
        )
        .await;
    res.status(StatusCode::OK);
    let mine = res.body["posts"].as_array().unwrap();
    assert_eq!(mine.len(), 4);
    assert!(mine
        .iter()
        .any(|p| p["id"] == json!(p4) && p["status"] == json!("hidden")));

    app.delete(&format!("/api/posts/{p4}"), Some(&author_cookie))
        .await
        .status(StatusCode::OK);
    let res = app
        .get("/api/posts/mine?limit=50", Some(&author_cookie))
        .await;
    res.status(StatusCode::OK);
    assert_eq!(res.body["posts"].as_array().unwrap().len(), 3);
    assert!(!res.body["posts"]
        .as_array()
        .unwrap()
        .iter()
        .any(|p| p["id"] == json!(p4)));

    // 管理端列表可按状态筛选，且包含已删除。
    let res = app
        .get(
            &format!("/api/admin/posts?author={author}&limit=50"),
            Some(&mod_cookie),
        )
        .await;
    res.status(StatusCode::OK);
    assert_eq!(res.body["posts"].as_array().unwrap().len(), 4);
    let res = app
        .get(
            &format!("/api/admin/posts?author={author}&status=deleted"),
            Some(&mod_cookie),
        )
        .await;
    res.status(StatusCode::OK);
    assert_eq!(res.body["posts"].as_array().unwrap().len(), 1);
    assert_eq!(res.body["posts"][0]["id"], json!(p4));

    // 游客列表不再包含已删除帖子。
    app.get(&format!("/api/posts/{p4}"), None)
        .await
        .status(StatusCode::NOT_FOUND);

    app.cleanup().await;
}

/// 审计日志查询：需要 audit:read；按事件与用户（操作者或目标）筛选；按 id 游标分页。
#[tokio::test]
async fn audit_logs_query_permissions_filters_and_cursor() {
    let Some(mut app) = TestApp::new().await else {
        return;
    };
    let admin_id = app.create_user("admin").await;
    let user_id = app.create_user("user").await;

    let target_a = Uuid::new_v4().to_string();
    let target_b = Uuid::new_v4().to_string();
    let target_c = Uuid::new_v4().to_string();

    repo::audit(
        &app.db,
        Some(&admin_id),
        repo::AUDIT_PASSKEY_COUNTER_REGRESSION,
        Some(&target_a),
        json!({ "blocked": true, "policy": "device_bound" }),
    )
    .await
    .unwrap();
    repo::audit(
        &app.db,
        Some(&admin_id),
        repo::AUDIT_PASSKEY_COUNTER_REGRESSION,
        Some(&target_b),
        json!({ "blocked": false, "policy": "synced" }),
    )
    .await
    .unwrap();
    repo::audit(
        &app.db,
        Some(&admin_id),
        repo::AUDIT_PASSKEY_DELETED,
        Some(&target_c),
        json!({}),
    )
    .await
    .unwrap();
    repo::audit(
        &app.db,
        Some(&admin_id),
        repo::AUDIT_ACCOUNT_STATUS_CHANGED,
        Some(&user_id),
        json!({ "from": "unverified", "to": "active", "source": "app" }),
    )
    .await
    .unwrap();

    // 普通用户没有 audit:read。
    let user_cookie = app.login(&user_id).await;
    let res = app.get("/api/admin/audit-logs", Some(&user_cookie)).await;
    res.status(StatusCode::FORBIDDEN);
    assert_eq!(res.error_code(), "forbidden");

    let admin_cookie = app.login(&admin_id).await;

    // 按事件 + 操作者筛选，limit=1 走两页游标。
    let first = app
        .get(
            &format!(
                "/api/admin/audit-logs?event=passkey_counter_regression&user_id={admin_id}&limit=1"
            ),
            Some(&admin_cookie),
        )
        .await;
    first.status(StatusCode::OK);
    let first_logs = first.body["logs"].as_array().unwrap();
    assert_eq!(first_logs.len(), 1);
    assert_eq!(first_logs[0]["target_id"], json!(target_b));
    assert_eq!(first_logs[0]["detail"]["blocked"], json!(false));
    let cursor = first.body["next_cursor"].as_str().unwrap().to_string();

    let second = app
        .get(
            &format!(
                "/api/admin/audit-logs?event=passkey_counter_regression&user_id={admin_id}&limit=1&cursor={cursor}"
            ),
            Some(&admin_cookie),
        )
        .await;
    second.status(StatusCode::OK);
    let second_logs = second.body["logs"].as_array().unwrap();
    assert_eq!(second_logs.len(), 1);
    assert_eq!(second_logs[0]["target_id"], json!(target_a));
    assert_eq!(second_logs[0]["detail"]["blocked"], json!(true));
    assert!(second.body["next_cursor"].is_null());

    // 按目标用户/对象筛选：目标命中同样生效。
    let by_target = app
        .get(
            &format!("/api/admin/audit-logs?event=passkey_counter_regression&user_id={target_a}"),
            Some(&admin_cookie),
        )
        .await;
    by_target.status(StatusCode::OK);
    let by_target_logs = by_target.body["logs"].as_array().unwrap();
    assert_eq!(by_target_logs.len(), 1);
    assert_eq!(by_target_logs[0]["target_id"], json!(target_a));

    let by_user_target = app
        .get(
            &format!("/api/admin/audit-logs?user_id={user_id}"),
            Some(&admin_cookie),
        )
        .await;
    by_user_target.status(StatusCode::OK);
    assert_eq!(by_user_target.body["logs"].as_array().unwrap().len(), 1);
    assert_eq!(
        by_user_target.body["logs"][0]["event"],
        json!(repo::AUDIT_ACCOUNT_STATUS_CHANGED)
    );

    // 非法筛选与游标返回 400。
    app.get(
        "/api/admin/audit-logs?user_id=not-a-uuid",
        Some(&admin_cookie),
    )
    .await
    .status(StatusCode::BAD_REQUEST);
    app.get("/api/admin/audit-logs?event=Bad-Event", Some(&admin_cookie))
        .await
        .status(StatusCode::BAD_REQUEST);
    app.get("/api/admin/audit-logs?cursor=0", Some(&admin_cookie))
        .await
        .status(StatusCode::BAD_REQUEST);

    app.cleanup().await;
}
