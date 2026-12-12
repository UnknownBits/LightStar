//! 笔记与统计。

use axum::extract::{Path, State};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::auth::{self, AuthUser};
use crate::error::{ApiError, ApiResult};
use crate::models::NoteRow;
use crate::repo;
use crate::state::AppState;

#[derive(Deserialize)]
pub struct CreateNoteRequest {
    pub title: String,
    #[serde(default)]
    pub content: String,
}

pub async fn list_notes(
    State(state): State<AppState>,
    user: AuthUser,
) -> ApiResult<Json<Vec<NoteRow>>> {
    Ok(Json(repo::notes_for_user(&state.db, &user.id).await?))
}

pub async fn create_note(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<CreateNoteRequest>,
) -> ApiResult<Json<NoteRow>> {
    let title = req.title.trim();
    if title.is_empty() {
        return Err(ApiError::bad_request("标题不能为空"));
    }
    if title.chars().count() > 120 {
        return Err(ApiError::bad_request("标题过长"));
    }
    let content = req.content.chars().take(20_000).collect::<String>();
    Ok(Json(
        repo::create_note(&state.db, &user.id, title, &content).await?,
    ))
}

#[derive(Deserialize)]
pub struct UpdateNoteRequest {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub content: Option<String>,
    #[serde(default)]
    pub pinned: Option<bool>,
}

pub async fn update_note(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i64>,
    Json(req): Json<UpdateNoteRequest>,
) -> ApiResult<Json<NoteRow>> {
    let mut patch = serde_json::Map::new();
    if let Some(title) = req.title {
        let title = title.trim().to_string();
        if title.is_empty() {
            return Err(ApiError::bad_request("标题不能为空"));
        }
        patch.insert("title".into(), json!(title));
    }
    if let Some(content) = req.content {
        patch.insert(
            "content".into(),
            json!(content.chars().take(20_000).collect::<String>()),
        );
    }
    if let Some(pinned) = req.pinned {
        patch.insert("pinned".into(), json!(pinned));
    }
    if patch.is_empty() {
        return Err(ApiError::bad_request("没有需要更新的字段"));
    }
    patch.insert("updated_at".into(), json!(auth::now_iso()));

    repo::update_note(&state.db, &user.id, id, Value::Object(patch))
        .await?
        .map(Json)
        .ok_or_else(|| ApiError::not_found("笔记不存在"))
}

pub async fn delete_note(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i64>,
) -> ApiResult<Json<Value>> {
    if !repo::delete_note(&state.db, &user.id, id).await? {
        return Err(ApiError::not_found("笔记不存在"));
    }
    Ok(Json(json!({ "ok": true })))
}

pub async fn stats(State(state): State<AppState>, user: AuthUser) -> ApiResult<Json<Value>> {
    let passkeys = repo::count_passkeys(&state.db, &user.id).await?;
    let (notes, pinned) = repo::note_stats(&state.db, &user.id).await?;
    Ok(Json(json!({
        "notes": notes,
        "pinned": pinned,
        "passkeys": passkeys,
    })))
}
