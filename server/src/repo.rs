use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::auth::now_iso;
use crate::db::{body, eq, json_patch, Db};
use crate::error::{ApiError, ApiResult};
use crate::models::{NoteRow, PasskeyRow, UserRow};
use crate::permissions::PermissionOverride;

const USERS: &str = "app_users";
const PASSKEYS: &str = "user_passkeys";
const NOTES: &str = "user_notes";
const PERMISSIONS: &str = "user_permissions";

#[derive(Debug, Deserialize)]
struct PermissionRow {
    permission: String,
    effect: String,
}

/// 读取个人权限覆盖。
pub async fn permission_overrides(
    db: &Db,
    user_id: &str,
) -> ApiResult<Vec<PermissionOverride>> {
    let rows: Vec<PermissionRow> = db
        .select(
            PERMISSIONS,
            vec![
                ("user_id".into(), eq(user_id)),
                ("select".into(), "permission,effect".into()),
            ],
        )
        .await?;
    Ok(rows
        .into_iter()
        .map(|r| PermissionOverride {
            permission: r.permission,
            effect: if r.effect == "deny" {
                crate::permissions::OverrideEffect::Deny
            } else {
                crate::permissions::OverrideEffect::Allow
            },
        })
        .collect())
}

/// 提升用户 token_version，使所有已签发 token 立即失效。
pub async fn bump_token_version(db: &Db, id: &str) -> ApiResult<()> {
    let current = token_version(db, id).await?.unwrap_or(0);
    db.update::<Value>(
        USERS,
        vec![("id".into(), eq(id))],
        json_patch(vec![("token_version".into(), json!(current + 1))]),
    )
    .await?;
    Ok(())
}

pub async fn token_version(db: &Db, id: &str) -> ApiResult<Option<i64>> {
    let rows: Vec<Value> = db
        .select(
            USERS,
            vec![("id".into(), eq(id)), ("select".into(), "token_version".into())],
        )
        .await?;
    Ok(rows
        .into_iter()
        .next()
        .and_then(|v| v.get("token_version").and_then(|n| n.as_i64())))
}


pub async fn user_by_email(db: &Db, email: &str) -> ApiResult<Option<UserRow>> {
    let rows: Vec<UserRow> = db
        .select(
            USERS,
            vec![
                ("email".into(), eq(email)),
                ("select".into(), "*".into()),
                ("limit".into(), "1".into()),
            ],
        )
        .await?;
    Ok(rows.into_iter().next())
}

pub async fn user_by_id(db: &Db, id: &str) -> ApiResult<Option<UserRow>> {
    let rows: Vec<UserRow> = db
        .select(
            USERS,
            vec![
                ("id".into(), eq(id)),
                ("select".into(), "*".into()),
                ("limit".into(), "1".into()),
            ],
        )
        .await?;
    Ok(rows.into_iter().next())
}

pub async fn create_user(
    db: &Db,
    email: &str,
    display_name: &str,
    password_hash: Option<&str>,
) -> ApiResult<UserRow> {
    let payload = body(vec![
        ("id", json!(Uuid::new_v4().to_string())),
        ("email", json!(email)),
        ("display_name", json!(display_name)),
        ("password_hash", json!(password_hash)),
        ("created_at", json!(now_iso())),
    ]);
    let rows: Vec<UserRow> = db.insert(USERS, payload).await?;
    rows.into_iter()
        .next()
        .ok_or_else(|| ApiError::internal("创建用户失败"))
}

pub async fn touch_login(db: &Db, id: &str) -> ApiResult<()> {
    db.update::<UserRow>(
        USERS,
        vec![("id".into(), eq(id))],
        json_patch(vec![("last_login_at", json!(now_iso()))]),
    )
    .await?;
    Ok(())
}

pub async fn passkeys_for_user(db: &Db, user_id: &str) -> ApiResult<Vec<PasskeyRow>> {
    db.select(
        PASSKEYS,
        vec![
            ("user_id".into(), eq(user_id)),
            ("select".into(), "*".into()),
            ("order".into(), "created_at.asc".into()),
        ],
    )
    .await
}

pub async fn passkey_by_id(db: &Db, credential_id: &str) -> ApiResult<Option<PasskeyRow>> {
    let rows: Vec<PasskeyRow> = db
        .select(
            PASSKEYS,
            vec![
                ("id".into(), eq(credential_id)),
                ("select".into(), "*".into()),
                ("limit".into(), "1".into()),
            ],
        )
        .await?;
    Ok(rows.into_iter().next())
}

pub async fn insert_passkey(
    db: &Db,
    id: &str,
    user_id: &str,
    label: &str,
    public_key: &str,
    sign_count: i64,
    transports: Option<&str>,
) -> ApiResult<PasskeyRow> {
    let payload = body(vec![
        ("id", json!(id)),
        ("user_id", json!(user_id)),
        ("label", json!(label)),
        ("public_key", json!(public_key)),
        ("sign_count", json!(sign_count)),
        ("transports", json!(transports)),
        ("created_at", json!(now_iso())),
    ]);
    let rows: Vec<PasskeyRow> = db.insert(PASSKEYS, payload).await?;
    rows.into_iter()
        .next()
        .ok_or_else(|| ApiError::internal("保存通行密钥失败"))
}

pub async fn update_passkey(
    db: &Db,
    id: &str,
    public_key: &str,
    sign_count: i64,
) -> ApiResult<()> {
    db.update::<PasskeyRow>(
        PASSKEYS,
        vec![("id".into(), eq(id))],
        json_patch(vec![
            ("public_key", json!(public_key)),
            ("sign_count", json!(sign_count)),
            ("last_used_at", json!(now_iso())),
        ]),
    )
    .await?;
    Ok(())
}

pub async fn delete_passkey(db: &Db, id: &str, user_id: &str) -> ApiResult<bool> {
    // 这里只需要判断记录是否存在，不能按完整 PasskeyRow 反序列化（只查了 id 列）。
    let rows: Vec<Value> = db
        .select(
            PASSKEYS,
            vec![
                ("id".into(), eq(id)),
                ("user_id".into(), eq(user_id)),
                ("select".into(), "id".into()),
            ],
        )
        .await?;
    if rows.is_empty() {
        return Ok(false);
    }
    db.delete(
        PASSKEYS,
        vec![("id".into(), eq(id)), ("user_id".into(), eq(user_id))],
    )
    .await?;
    Ok(true)
}

pub async fn count_passkeys(db: &Db, user_id: &str) -> ApiResult<usize> {
    Ok(passkeys_for_user(db, user_id).await?.len())
}

pub async fn notes_for_user(db: &Db, user_id: &str) -> ApiResult<Vec<NoteRow>> {
    db.select(
        NOTES,
        vec![
            ("owner_id".into(), eq(user_id)),
            ("select".into(), "*".into()),
            ("order".into(), "pinned.desc,updated_at.desc".into()),
        ],
    )
    .await
}

pub async fn create_note(
    db: &Db,
    user_id: &str,
    title: &str,
    content: &str,
) -> ApiResult<NoteRow> {
    let now = now_iso();
    let payload = body(vec![
        ("owner_id", json!(user_id)),
        ("title", json!(title)),
        ("content", json!(content)),
        ("pinned", json!(false)),
        ("created_at", json!(now)),
        ("updated_at", json!(now)),
    ]);
    let rows: Vec<NoteRow> = db.insert(NOTES, payload).await?;
    rows.into_iter()
        .next()
        .ok_or_else(|| ApiError::internal("保存笔记失败"))
}

pub async fn update_note(
    db: &Db,
    user_id: &str,
    id: i64,
    patch: serde_json::Value,
) -> ApiResult<Option<NoteRow>> {
    let rows: Vec<NoteRow> = db
        .update(
            NOTES,
            vec![("id".into(), eq(id.to_string())), ("owner_id".into(), eq(user_id))],
            patch,
        )
        .await?;
    Ok(rows.into_iter().next())
}

pub async fn delete_note(db: &Db, user_id: &str, id: i64) -> ApiResult<bool> {
    let rows: Vec<Value> = db
        .select(
            NOTES,
            vec![
                ("id".into(), eq(id.to_string())),
                ("owner_id".into(), eq(user_id)),
                ("select".into(), "id".into()),
            ],
        )
        .await?;
    if rows.is_empty() {
        return Ok(false);
    }
    db.delete(
        NOTES,
        vec![("id".into(), eq(id.to_string())), ("owner_id".into(), eq(user_id))],
    )
    .await?;
    Ok(true)
}

pub async fn note_stats(db: &Db, user_id: &str) -> ApiResult<(i64, i64)> {
    let notes = notes_for_user(db, user_id).await?;
    let pinned = notes.iter().filter(|n| n.pinned).count() as i64;
    Ok((notes.len() as i64, pinned))
}
