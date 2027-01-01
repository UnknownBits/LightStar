//! 帖子评论接口：公开读取、登录评论、作者删除与版主隐藏/恢复。
//!
//! 评论为纯文本，不做 Markdown 渲染；隐藏或已删除的评论只对版主可见，
//! 对普通用户与游客一律表现为不存在（404 或不出现在列表里）。

use std::time::Duration;

use axum::extract::{Path, State};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::common::{audit_best_effort, parse_uuid_field};
use super::posts::{check_content_limit, post_visible, AuthorView};
use crate::auth::{AuthUser, OptionalAuthUser};
use crate::content;
use crate::error::{ApiError, ApiResult};
use crate::permissions;
use crate::repo::{self, CommentRecord, PostRecord};
use crate::state::AppState;

#[derive(Debug, Clone, Serialize)]
pub struct CommentView {
    pub id: String,
    pub post_id: String,
    pub author: AuthorView,
    pub content: String,
    pub status: String,
    pub created_at: String,
    pub deleted_at: Option<String>,
    pub can_delete: bool,
    pub can_moderate: bool,
}

fn comment_view(comment: &CommentRecord, viewer: Option<&AuthUser>) -> CommentView {
    let is_moderator = viewer.is_some_and(|user| user.can(permissions::POST_MODERATE));
    let is_author =
        viewer.is_some_and(|user| comment.author_id.as_deref() == Some(user.id.as_str()));
    CommentView {
        id: comment.id.clone(),
        post_id: comment.post_id.clone(),
        author: AuthorView::from_join(comment.author_id.clone(), comment.author_name.clone()),
        content: comment.content.clone(),
        status: comment.status.clone(),
        created_at: comment.created_at.clone(),
        deleted_at: comment.deleted_at.clone(),
        can_delete: if is_moderator {
            comment.status != "deleted"
        } else {
            is_author && comment.status == "published"
        },
        can_moderate: is_moderator,
    }
}

#[derive(Debug, Serialize)]
pub struct CommentListResponse {
    pub comments: Vec<CommentView>,
}

/// 公开评论列表：帖子对请求者不可见时返回 404；版主可看到全部状态。
pub async fn list_comments(
    State(state): State<AppState>,
    viewer: OptionalAuthUser,
    Path(id): Path<String>,
) -> ApiResult<Json<CommentListResponse>> {
    let id = parse_uuid_field(&id, "帖子 ID")?;
    let post = repo::post_by_id(&state.db, &id)
        .await?
        .ok_or_else(|| ApiError::not_found("帖子不存在"))?;
    if !post_visible(viewer.0.as_ref(), &post) {
        return Err(ApiError::not_found("帖子不存在"));
    }
    let include_all = viewer
        .0
        .as_ref()
        .is_some_and(|user| user.can(permissions::POST_MODERATE));
    let rows = repo::comments_for_post(&state.db, &post.id, include_all).await?;
    let comments = rows
        .iter()
        .map(|comment| comment_view(comment, viewer.0.as_ref()))
        .collect();
    Ok(Json(CommentListResponse { comments }))
}

#[derive(Debug, Deserialize)]
pub struct CreateCommentRequest {
    pub content: String,
}

/// 发表评论：需要 `post:create`，帖子必须为已发布且未锁定评论。
pub async fn create_comment(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
    Json(req): Json<CreateCommentRequest>,
) -> ApiResult<Json<Value>> {
    user.require(permissions::POST_CREATE)?;
    let id = parse_uuid_field(&id, "帖子 ID")?;
    let post = repo::post_by_id(&state.db, &id)
        .await?
        .ok_or_else(|| ApiError::not_found("帖子不存在"))?;
    if !post_visible(Some(&user), &post) {
        return Err(ApiError::not_found("帖子不存在"));
    }
    ensure_commentable(&post)?;

    let body = content::normalize_text(&req.content, "评论内容", 1, 2000)?;

    check_content_limit(
        &state,
        &user,
        "comment",
        10,
        Duration::from_secs(60),
        "评论过于频繁",
    )
    .await?;

    let comment = repo::insert_comment(&state.db, &post.id, &user.id, &body).await?;
    Ok(Json(json!({
        "comment": comment_view(&comment, Some(&user)),
    })))
}

/// 评论前置条件：帖子已发布且未锁定评论；对作者可见的隐藏帖子给出明确冲突。
fn ensure_commentable(post: &PostRecord) -> ApiResult<()> {
    if post.status != "published" {
        return Err(ApiError::conflict("帖子当前状态不可评论"));
    }
    if post.comments_locked {
        return Err(ApiError::conflict("评论已锁定"));
    }
    Ok(())
}

/// 删除评论：作者可删自己的已发布评论（不审计）；版主可删任意未删除评论（审计）。
pub async fn delete_comment(
    State(state): State<AppState>,
    user: AuthUser,
    Path((id, comment_id)): Path<(String, String)>,
) -> ApiResult<Json<Value>> {
    let post_id = parse_uuid_field(&id, "帖子 ID")?;
    let comment_id = parse_uuid_field(&comment_id, "评论 ID")?;
    let post = repo::post_by_id(&state.db, &post_id)
        .await?
        .ok_or_else(|| ApiError::not_found("帖子不存在"))?;
    let comment = repo::comment_by_id(&state.db, &post.id, &comment_id)
        .await?
        .ok_or_else(|| ApiError::not_found("评论不存在"))?;

    let is_moderator = user.can(permissions::POST_MODERATE);
    let is_author = comment.author_id.as_deref() == Some(user.id.as_str());

    if is_author && comment.status == "published" {
        repo::soft_delete_comment(&state.db, &comment.id).await?;
        return Ok(Json(json!({ "ok": true })));
    }
    if !is_moderator {
        // 隐藏/已删除评论、他人的评论对普通用户一律 404，不泄露存在性。
        return Err(ApiError::not_found("评论不存在"));
    }
    if comment.status == "deleted" {
        return Err(ApiError::conflict("评论已删除"));
    }
    repo::soft_delete_comment(&state.db, &comment.id).await?;
    audit_best_effort(
        &state,
        &user.id,
        repo::AUDIT_POST_COMMENT_MODERATED,
        &comment.id,
        json!({
            "action": "delete",
            "post_id": post.id,
            "author_id": comment.author_id,
        }),
    )
    .await;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Debug, Deserialize)]
pub struct ModerateCommentRequest {
    pub action: String,
}

/// 版主操作评论：`hide` / `restore`；无变化不写审计。
pub async fn moderate_comment(
    State(state): State<AppState>,
    user: AuthUser,
    Path((id, comment_id)): Path<(String, String)>,
    Json(req): Json<ModerateCommentRequest>,
) -> ApiResult<Json<Value>> {
    user.require(permissions::POST_MODERATE)?;
    let post_id = parse_uuid_field(&id, "帖子 ID")?;
    let comment_id = parse_uuid_field(&comment_id, "评论 ID")?;
    let post = repo::post_by_id(&state.db, &post_id)
        .await?
        .ok_or_else(|| ApiError::not_found("帖子不存在"))?;
    let comment = repo::comment_by_id(&state.db, &post.id, &comment_id)
        .await?
        .ok_or_else(|| ApiError::not_found("评论不存在"))?;

    match req.action.trim() {
        "hide" => match comment.status.as_str() {
            "hidden" => {}
            "deleted" => return Err(ApiError::conflict("已删除评论不能隐藏")),
            _ => {
                repo::hide_comment(&state.db, &comment.id).await?;
                audit_best_effort(
                    &state,
                    &user.id,
                    repo::AUDIT_POST_COMMENT_MODERATED,
                    &comment.id,
                    json!({ "action": "hide", "post_id": post.id }),
                )
                .await;
            }
        },
        "restore" => match comment.status.as_str() {
            "published" => return Err(ApiError::conflict("评论未处于隐藏或删除状态")),
            from => {
                repo::restore_comment(&state.db, &comment.id).await?;
                audit_best_effort(
                    &state,
                    &user.id,
                    repo::AUDIT_POST_COMMENT_MODERATED,
                    &comment.id,
                    json!({ "action": "restore", "from": from, "post_id": post.id }),
                )
                .await;
            }
        },
        _ => return Err(ApiError::bad_request("未知操作，支持 hide 或 restore")),
    }

    Ok(Json(json!({ "ok": true })))
}
