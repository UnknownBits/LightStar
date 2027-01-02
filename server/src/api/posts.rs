//! 帖子接口：公开列表/详情、作者发布编辑删除、版主管理。
//!
//! 游客可读：公开 GET 使用 `OptionalAuthUser`，未登录也能读取已发布内容；
//! 隐藏帖子仅作者与版主可见，已删除帖子仅版主可见，对无权者一律 404。

use std::time::Duration;

use axum::extract::{Path, Query, State};
use axum::Json;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use super::common::{audit_best_effort, parse_uuid_field};
use crate::auth::{AuthUser, OptionalAuthUser};
use crate::content;
use crate::content_limit;
use crate::error::{ApiError, ApiResult};
use crate::permissions;
use crate::repo::{self, PostRecord, PostSort};
use crate::state::AppState;

/// 列表摘要中作者展示：注销账户后 `id` 为 `null`，名称显示「已注销用户」。
#[derive(Debug, Clone, Serialize)]
pub(crate) struct AuthorView {
    pub id: Option<String>,
    pub display_name: String,
}

impl AuthorView {
    pub(crate) fn from_join(id: Option<String>, name: Option<String>) -> Self {
        match id {
            Some(id) => Self {
                id: Some(id),
                display_name: name.unwrap_or_else(|| "用户".to_string()),
            },
            None => Self {
                id: None,
                display_name: "已注销用户".to_string(),
            },
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct PostCategoryBrief {
    pub id: String,
    pub slug: String,
    pub name: String,
    pub icon: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PostSummary {
    pub id: String,
    pub title: String,
    pub excerpt: String,
    pub category: PostCategoryBrief,
    pub author: AuthorView,
    pub status: String,
    pub pinned: bool,
    pub featured: bool,
    pub comments_locked: bool,
    pub moderation_note: Option<String>,
    pub deleted_at: Option<String>,
    pub comment_count: i64,
    pub created_at: String,
    pub updated_at: String,
    pub last_activity_at: String,
}

impl From<&PostRecord> for PostSummary {
    fn from(record: &PostRecord) -> Self {
        Self {
            id: record.id.clone(),
            title: record.title.clone(),
            excerpt: record.excerpt.clone(),
            category: PostCategoryBrief {
                id: record.category_id.clone(),
                slug: record.category_slug.clone(),
                name: record.category_name.clone(),
                icon: record.category_icon.clone(),
            },
            author: AuthorView::from_join(record.author_id.clone(), record.author_name.clone()),
            status: record.status.clone(),
            pinned: record.pinned,
            featured: record.featured,
            comments_locked: record.comments_locked,
            moderation_note: record.moderation_note.clone(),
            deleted_at: record.deleted_at.clone(),
            comment_count: record.comment_count,
            created_at: record.created_at.clone(),
            updated_at: record.updated_at.clone(),
            last_activity_at: record.last_activity_at.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct PostDetail {
    #[serde(flatten)]
    pub summary: PostSummary,
    /// Markdown 源文（编辑时回填；详情正文以服务端渲染的 `content_html` 为准）。
    pub content: String,
    pub content_html: String,
}

#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct PostCapabilities {
    pub can_edit: bool,
    pub can_delete: bool,
    pub can_moderate: bool,
    pub can_comment: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct PostResponse {
    pub post: PostDetail,
    pub capabilities: PostCapabilities,
}

#[derive(Debug, Clone, Serialize)]
pub struct PostListResponse {
    pub posts: Vec<PostSummary>,
    pub next_cursor: Option<String>,
}

/// 帖子可见性：published 公开；hidden 仅作者与版主；deleted 仅版主。
pub(crate) fn post_visible(viewer: Option<&AuthUser>, post: &PostRecord) -> bool {
    match post.status.as_str() {
        "published" => true,
        "hidden" => viewer.is_some_and(|user| {
            user.can(permissions::POST_MODERATE)
                || post.author_id.as_deref() == Some(user.id.as_str())
        }),
        "deleted" => viewer.is_some_and(|user| user.can(permissions::POST_MODERATE)),
        _ => false,
    }
}

fn post_capabilities(viewer: Option<&AuthUser>, post: &PostRecord) -> PostCapabilities {
    let Some(user) = viewer else {
        return PostCapabilities::default();
    };
    let is_moderator = user.can(permissions::POST_MODERATE);
    let is_author = post.author_id.as_deref() == Some(user.id.as_str());
    let is_published = post.status == "published";
    PostCapabilities {
        can_edit: is_published && is_author && user.can(permissions::POST_CREATE),
        can_delete: match post.status.as_str() {
            "published" | "hidden" => is_author || is_moderator,
            _ => false,
        },
        can_moderate: is_moderator,
        can_comment: is_published && !post.comments_locked && user.can(permissions::POST_CREATE),
    }
}

fn detail_response(record: &PostRecord, viewer: Option<&AuthUser>) -> PostResponse {
    PostResponse {
        post: PostDetail {
            summary: PostSummary::from(record),
            content: record.content.clone(),
            content_html: content::render_markdown(&record.content),
        },
        capabilities: post_capabilities(viewer, record),
    }
}

fn encode_cursor(cursor: &repo::PostCursor) -> String {
    let raw = format!(
        "{}|{}|{}",
        if cursor.pinned { 1 } else { 0 },
        cursor.time,
        cursor.id
    );
    URL_SAFE_NO_PAD.encode(raw.as_bytes())
}

fn invalid_cursor() -> ApiError {
    ApiError::bad_request("分页游标无效")
}

fn valid_cursor_time(value: &str) -> bool {
    // 期望格式：YYYY-MM-DDTHH:MM:SS.ffffffZ（27 个 ASCII 字符）
    if value.len() != 27 {
        return false;
    }
    let bytes = value.as_bytes();
    for (index, ch) in bytes.iter().enumerate() {
        let ok = match index {
            4 | 7 => *ch == b'-',
            10 => *ch == b'T',
            13 | 16 => *ch == b':',
            19 => *ch == b'.',
            26 => *ch == b'Z',
            _ => ch.is_ascii_digit(),
        };
        if !ok {
            return false;
        }
    }
    let parse = |range: std::ops::Range<usize>| value[range].parse::<u32>().ok();
    let (Some(year), Some(month), Some(day), Some(hour), Some(minute), Some(second)) = (
        parse(0..4),
        parse(5..7),
        parse(8..10),
        parse(11..13),
        parse(14..16),
        parse(17..19),
    ) else {
        return false;
    };
    if year == 0 || hour > 23 || minute > 59 || second > 59 {
        return false;
    }
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let max_day = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if leap {
                29
            } else {
                28
            }
        }
        _ => return false,
    };
    day >= 1 && day <= max_day
}

fn decode_cursor(raw: &str) -> ApiResult<repo::PostCursor> {
    let bytes = URL_SAFE_NO_PAD
        .decode(raw.trim())
        .map_err(|_| invalid_cursor())?;
    let text = String::from_utf8(bytes).map_err(|_| invalid_cursor())?;
    let mut parts = text.splitn(3, '|');
    let pinned = parts.next().ok_or_else(invalid_cursor)?;
    let time = parts.next().ok_or_else(invalid_cursor)?;
    let id = parts.next().ok_or_else(invalid_cursor)?;
    let pinned = match pinned {
        "0" => false,
        "1" => true,
        _ => return Err(invalid_cursor()),
    };
    if !valid_cursor_time(time) {
        return Err(invalid_cursor());
    }
    let id = Uuid::parse_str(id)
        .map_err(|_| invalid_cursor())?
        .to_string();
    Ok(repo::PostCursor {
        pinned,
        time: time.to_string(),
        id,
    })
}

fn cursor_from_record(sort: PostSort, record: &PostRecord) -> repo::PostCursor {
    repo::PostCursor {
        pinned: record.pinned,
        time: sort.exact_time(record).to_string(),
        id: record.id.clone(),
    }
}

fn build_list_response(
    mut records: Vec<PostRecord>,
    limit: usize,
    sort: PostSort,
) -> PostListResponse {
    let next_cursor = if records.len() > limit {
        records.truncate(limit);
        records
            .last()
            .map(|last| encode_cursor(&cursor_from_record(sort, last)))
    } else {
        None
    };
    let posts = records.iter().map(PostSummary::from).collect();
    PostListResponse { posts, next_cursor }
}

fn parse_sort(raw: Option<&str>) -> ApiResult<PostSort> {
    match raw.map(str::trim).filter(|value| !value.is_empty()) {
        None | Some("latest") => Ok(PostSort::Latest),
        Some("active") => Ok(PostSort::Active),
        Some(_) => Err(ApiError::bad_request("sort 只能是 latest 或 active")),
    }
}

fn parse_limit(raw: Option<&str>) -> ApiResult<i64> {
    let Some(raw) = raw.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(20);
    };
    let value: i64 = raw
        .parse()
        .map_err(|_| ApiError::bad_request("limit 必须是整数"))?;
    if value < 1 {
        return Err(ApiError::bad_request("limit 必须大于 0"));
    }
    Ok(value.min(50))
}

fn parse_optional_uuid(raw: Option<&str>, field: &str) -> ApiResult<Option<String>> {
    match raw.map(str::trim).filter(|value| !value.is_empty()) {
        None => Ok(None),
        Some(value) => Ok(Some(parse_uuid_field(value, field)?)),
    }
}

fn parse_cursor(raw: Option<&str>) -> ApiResult<Option<repo::PostCursor>> {
    raw.map(str::trim)
        .filter(|value| !value.is_empty())
        .map(decode_cursor)
        .transpose()
}

fn parse_category_slug(raw: Option<&str>) -> Option<&str> {
    raw.map(str::trim).filter(|value| !value.is_empty())
}

/// 校验当前用户是否满足板块的额外发帖权限（如公告板块要求 `post:announce`）。
fn ensure_category_post_permission(user: &AuthUser, required: &Option<String>) -> ApiResult<()> {
    if let Some(required) = required.as_deref() {
        if !user.can(required) {
            return Err(ApiError::forbidden(format!("缺少权限：{required}")));
        }
    }
    Ok(())
}

/// 按用户固定窗口限流；超限返回 429 + `Retry-After`。
pub(crate) async fn check_content_limit(
    state: &AppState,
    user: &AuthUser,
    scope: &str,
    limit: u32,
    window: Duration,
    action: &str,
) -> ApiResult<()> {
    let key = content_limit::user_key(scope, &user.id);
    if let Err(retry_after) = state.content_limiter.check(&key, limit, window).await {
        return Err(ApiError::too_many_requests_after(
            format!("{action}，请 {retry_after} 秒后再试"),
            retry_after,
        ));
    }
    Ok(())
}

#[derive(Debug, Deserialize)]
pub struct ListPostsQuery {
    pub category: Option<String>,
    pub author: Option<String>,
    pub feed: Option<String>,
    pub sort: Option<String>,
    pub limit: Option<String>,
    pub cursor: Option<String>,
}

/// 公开帖子列表：只返回已发布帖子，游客可访问；`feed=following` 需要登录并只看关注的人。
pub async fn list_posts(
    State(state): State<AppState>,
    viewer: OptionalAuthUser,
    Query(query): Query<ListPostsQuery>,
) -> ApiResult<Json<PostListResponse>> {
    let sort = parse_sort(query.sort.as_deref())?;
    let limit = parse_limit(query.limit.as_deref())?;
    let author_id = parse_optional_uuid(query.author.as_deref(), "作者 ID")?;
    let category_slug = parse_category_slug(query.category.as_deref());
    let cursor = parse_cursor(query.cursor.as_deref())?;
    let feed = query
        .feed
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let following_of = match feed {
        None | Some("all") => None,
        Some("following") => {
            if author_id.is_some() {
                return Err(ApiError::bad_request(
                    "feed=following 不能与 author 参数同时使用",
                ));
            }
            let Some(user) = viewer.0 else {
                return Err(ApiError::unauthorized("登录后才能查看关注动态"));
            };
            Some(user.id)
        }
        Some(_) => return Err(ApiError::bad_request("feed 只支持 all 或 following")),
    };

    let records = repo::list_public_posts(
        &state.db,
        repo::PublicPostFilter {
            category_slug,
            author_id: author_id.as_deref(),
            following_of: following_of.as_deref(),
            sort,
            cursor: cursor.as_ref(),
            limit: limit + 1,
        },
    )
    .await?;

    Ok(Json(build_list_response(records, limit as usize, sort)))
}

#[derive(Debug, Deserialize)]
pub struct ListMineQuery {
    pub sort: Option<String>,
    pub limit: Option<String>,
    pub cursor: Option<String>,
}

/// 自己的帖子：包含已发布与被隐藏的，不含已删除。
pub async fn list_my_posts(
    State(state): State<AppState>,
    user: AuthUser,
    Query(query): Query<ListMineQuery>,
) -> ApiResult<Json<PostListResponse>> {
    let sort = parse_sort(query.sort.as_deref())?;
    let limit = parse_limit(query.limit.as_deref())?;
    let cursor = parse_cursor(query.cursor.as_deref())?;
    let records =
        repo::list_user_posts(&state.db, &user.id, sort, cursor.as_ref(), limit + 1).await?;
    Ok(Json(build_list_response(records, limit as usize, sort)))
}

#[derive(Debug, Deserialize)]
pub struct ListAdminQuery {
    pub status: Option<String>,
    pub category: Option<String>,
    pub author: Option<String>,
    pub sort: Option<String>,
    pub limit: Option<String>,
    pub cursor: Option<String>,
}

/// 管理端帖子列表：版主可筛选全部状态。
pub async fn list_admin_posts(
    State(state): State<AppState>,
    user: AuthUser,
    Query(query): Query<ListAdminQuery>,
) -> ApiResult<Json<PostListResponse>> {
    user.require(permissions::POST_MODERATE)?;
    let sort = parse_sort(query.sort.as_deref())?;
    let limit = parse_limit(query.limit.as_deref())?;
    let status = query
        .status
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    if let Some(status) = status {
        if !matches!(status, "published" | "hidden" | "deleted") {
            return Err(ApiError::bad_request(
                "status 只能是 published、hidden 或 deleted",
            ));
        }
    }
    let category_slug = parse_category_slug(query.category.as_deref());
    let author_id = parse_optional_uuid(query.author.as_deref(), "作者 ID")?;
    let cursor = parse_cursor(query.cursor.as_deref())?;

    let records = repo::list_admin_posts(
        &state.db,
        repo::AdminPostFilter {
            status,
            category_slug,
            author_id: author_id.as_deref(),
            sort,
            cursor: cursor.as_ref(),
            limit: limit + 1,
        },
    )
    .await?;

    Ok(Json(build_list_response(records, limit as usize, sort)))
}

/// 帖子详情：游客可读已发布帖子；隐藏/删除内容对无权者返回 404。
pub async fn get_post(
    State(state): State<AppState>,
    viewer: OptionalAuthUser,
    Path(id): Path<String>,
) -> ApiResult<Json<PostResponse>> {
    let id = parse_uuid_field(&id, "帖子 ID")?;
    let post = repo::post_by_id(&state.db, &id)
        .await?
        .ok_or_else(|| ApiError::not_found("帖子不存在"))?;
    if !post_visible(viewer.0.as_ref(), &post) {
        return Err(ApiError::not_found("帖子不存在"));
    }
    Ok(Json(detail_response(&post, viewer.0.as_ref())))
}

#[derive(Debug, Deserialize)]
pub struct CreatePostRequest {
    pub category_id: String,
    pub title: String,
    pub content: String,
}

/// 发布帖子：需要 `post:create`，且满足板块额外权限要求（如公告 `post:announce`）。
pub async fn create_post(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<CreatePostRequest>,
) -> ApiResult<Json<PostResponse>> {
    user.require(permissions::POST_CREATE)?;
    let category_id = parse_uuid_field(&req.category_id, "板块 ID")?;
    let category = repo::category_by_id(&state.db, &category_id)
        .await?
        .ok_or_else(|| ApiError::bad_request("板块不存在"))?;
    if !category.is_active {
        return Err(ApiError::bad_request("该板块已停用，无法发帖"));
    }
    ensure_category_post_permission(&user, &category.required_permission)?;

    let title = content::normalize_text(&req.title, "标题", 1, 120)?;
    let body = content::normalize_text(&req.content, "正文", 1, 50_000)?;
    let excerpt = content::build_excerpt(&body);

    check_content_limit(
        &state,
        &user,
        "post",
        5,
        Duration::from_secs(10 * 60),
        "发帖过于频繁",
    )
    .await?;

    let id = repo::insert_post(&state.db, &user.id, &category.id, &title, &body, &excerpt).await?;
    let post = repo::post_by_id(&state.db, &id)
        .await?
        .ok_or_else(|| ApiError::internal("读取新帖子失败"))?;
    Ok(Json(detail_response(&post, Some(&user))))
}

#[derive(Debug, Deserialize)]
pub struct UpdatePostRequest {
    #[serde(default)]
    pub category_id: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub content: Option<String>,
}

/// 作者编辑帖子：需要 `post:create`，仅作者本人且处于已发布状态。
pub async fn update_post(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
    Json(req): Json<UpdatePostRequest>,
) -> ApiResult<Json<PostResponse>> {
    user.require(permissions::POST_CREATE)?;
    let id = parse_uuid_field(&id, "帖子 ID")?;
    let post = repo::post_by_id(&state.db, &id)
        .await?
        .ok_or_else(|| ApiError::not_found("帖子不存在"))?;
    if !post_visible(Some(&user), &post) {
        return Err(ApiError::not_found("帖子不存在"));
    }
    if post.author_id.as_deref() != Some(user.id.as_str()) {
        return Err(ApiError::forbidden("只能编辑自己的帖子"));
    }
    if post.status != "published" {
        return Err(ApiError::conflict("帖子当前状态不可编辑"));
    }
    if req.category_id.is_none() && req.title.is_none() && req.content.is_none() {
        return Err(ApiError::bad_request("没有需要更新的字段"));
    }

    let new_title = req
        .title
        .as_deref()
        .map(|value| content::normalize_text(value, "标题", 1, 120))
        .transpose()?;
    let new_content = req
        .content
        .as_deref()
        .map(|value| content::normalize_text(value, "正文", 1, 50_000))
        .transpose()?;
    let new_excerpt = new_content.as_deref().map(content::build_excerpt);

    let mut new_category_id: Option<String> = None;
    if let Some(raw_category) = req.category_id.as_deref() {
        let category_id = parse_uuid_field(raw_category, "板块 ID")?;
        if category_id != post.category_id {
            let category = repo::category_by_id(&state.db, &category_id)
                .await?
                .ok_or_else(|| ApiError::bad_request("板块不存在"))?;
            if !category.is_active {
                return Err(ApiError::bad_request("该板块已停用，无法迁入"));
            }
            ensure_category_post_permission(&user, &category.required_permission)?;
            new_category_id = Some(category.id);
        }
    }

    let title_changed = new_title
        .as_deref()
        .is_some_and(|value| value != post.title);
    let content_changed = new_content
        .as_deref()
        .is_some_and(|value| value != post.content);
    let category_changed = new_category_id.is_some();
    if !title_changed && !content_changed && !category_changed {
        return Ok(Json(detail_response(&post, Some(&user))));
    }

    let title_patch = if title_changed {
        new_title.as_deref()
    } else {
        None
    };
    let content_patch = if content_changed {
        new_content.as_deref()
    } else {
        None
    };
    let excerpt_patch = if content_changed {
        new_excerpt.as_deref()
    } else {
        None
    };

    repo::update_post_fields(
        &state.db,
        &post.id,
        title_patch,
        content_patch,
        excerpt_patch,
        new_category_id.as_deref(),
    )
    .await?;

    let updated = repo::post_by_id(&state.db, &post.id)
        .await?
        .ok_or_else(|| ApiError::internal("读取更新后的帖子失败"))?;
    Ok(Json(detail_response(&updated, Some(&user))))
}

/// 删除帖子（软删除）：作者可删除自己的已发布/隐藏帖子；版主可删除任意未删除帖子。
pub async fn delete_post(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let id = parse_uuid_field(&id, "帖子 ID")?;
    let post = repo::post_by_id(&state.db, &id)
        .await?
        .ok_or_else(|| ApiError::not_found("帖子不存在"))?;

    let is_author = post.author_id.as_deref() == Some(user.id.as_str());
    if is_author && matches!(post.status.as_str(), "published" | "hidden") {
        repo::soft_delete_post(&state.db, &post.id).await?;
        audit_best_effort(
            &state,
            &user.id,
            repo::AUDIT_POST_DELETED,
            &post.id,
            json!({ "by": "author", "title": post.title }),
        )
        .await;
        return Ok(Json(json!({ "ok": true })));
    }

    if !post_visible(Some(&user), &post) {
        return Err(ApiError::not_found("帖子不存在"));
    }
    if !user.can(permissions::POST_MODERATE) {
        return Err(ApiError::forbidden("无权删除该帖子"));
    }
    if post.status == "deleted" {
        return Err(ApiError::conflict("帖子已删除"));
    }

    repo::soft_delete_post(&state.db, &post.id).await?;
    audit_best_effort(
        &state,
        &user.id,
        repo::AUDIT_POST_DELETED,
        &post.id,
        json!({ "by": "moderator", "title": post.title }),
    )
    .await;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Debug, Deserialize)]
pub struct ModeratePostRequest {
    pub action: String,
    #[serde(default)]
    pub note: Option<String>,
}

/// 版主操作帖子：置顶、精华、锁定评论、隐藏、恢复。
pub async fn moderate_post(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
    Json(req): Json<ModeratePostRequest>,
) -> ApiResult<Json<Value>> {
    user.require(permissions::POST_MODERATE)?;
    let id = parse_uuid_field(&id, "帖子 ID")?;
    let post = repo::post_by_id(&state.db, &id)
        .await?
        .ok_or_else(|| ApiError::not_found("帖子不存在"))?;
    let action = req.action.trim();

    match action {
        "pin" | "unpin" => {
            if post.status == "deleted" {
                return Err(ApiError::conflict("已删除帖子只能恢复"));
            }
            let desired = action == "pin";
            if post.pinned == desired {
                return Ok(Json(json!({ "ok": true })));
            }
            repo::set_post_pinned(&state.db, &post.id, desired).await?;
            audit_best_effort(
                &state,
                &user.id,
                repo::AUDIT_POST_MODERATED,
                &post.id,
                json!({ "action": action }),
            )
            .await;
        }
        "feature" | "unfeature" => {
            if post.status == "deleted" {
                return Err(ApiError::conflict("已删除帖子只能恢复"));
            }
            let desired = action == "feature";
            if post.featured == desired {
                return Ok(Json(json!({ "ok": true })));
            }
            repo::set_post_featured(&state.db, &post.id, desired).await?;
            audit_best_effort(
                &state,
                &user.id,
                repo::AUDIT_POST_MODERATED,
                &post.id,
                json!({ "action": action }),
            )
            .await;
        }
        "lock" | "unlock" => {
            if post.status != "published" {
                return Err(ApiError::conflict("仅已发布的帖子可以锁定或解锁评论"));
            }
            let desired = action == "lock";
            if post.comments_locked == desired {
                return Ok(Json(json!({ "ok": true })));
            }
            repo::set_post_comments_locked(&state.db, &post.id, desired).await?;
            audit_best_effort(
                &state,
                &user.id,
                repo::AUDIT_POST_MODERATED,
                &post.id,
                json!({ "action": action }),
            )
            .await;
        }
        "hide" => {
            if post.status == "deleted" {
                return Err(ApiError::conflict("已删除帖子不能隐藏"));
            }
            if post.status == "hidden" {
                return Ok(Json(json!({ "ok": true })));
            }
            let note = content::normalize_optional_text(req.note.as_deref(), "处理说明", 200)?;
            repo::hide_post(&state.db, &post.id, note.as_deref()).await?;
            audit_best_effort(
                &state,
                &user.id,
                repo::AUDIT_POST_MODERATED,
                &post.id,
                json!({ "action": "hide", "note": note }),
            )
            .await;
        }
        "restore" => {
            if post.status == "published" {
                return Err(ApiError::conflict("帖子未处于隐藏或删除状态"));
            }
            repo::restore_post(&state.db, &post.id).await?;
            audit_best_effort(
                &state,
                &user.id,
                repo::AUDIT_POST_MODERATED,
                &post.id,
                json!({ "action": "restore", "from": post.status }),
            )
            .await;
        }
        _ => {
            return Err(ApiError::bad_request(
                "未知操作，支持 pin/unpin/feature/unfeature/lock/unlock/hide/restore",
            ))
        }
    }

    Ok(Json(json!({ "ok": true })))
}
