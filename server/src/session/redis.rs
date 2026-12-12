//! Redis 会话后端：多实例共享、重启不掉线。

use std::collections::HashMap;

use axum::http::StatusCode;
use redis::aio::ConnectionManager;
use redis::AsyncCommands;

use super::{
    info_of, is_alive, unix_now, Session, SessionInfo, SESSION_IDLE_SECS, SESSION_MAX_SECS,
};
use crate::error::{ApiError, ApiResult};

/// Redis key 前缀，避免与其他应用共用实例时冲突。
const KEY_PREFIX: &str = "lightstar";

fn store_unavailable(err: redis::RedisError) -> ApiError {
    tracing::error!(error = %err, "Redis 会话操作失败");
    ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "session_store_unavailable",
        "会话服务暂时不可用，请稍后重试",
    )
}

fn session_key(sid: &str) -> String {
    format!("{KEY_PREFIX}:session:{sid}")
}

fn user_sessions_key(user_id: &str) -> String {
    format!("{KEY_PREFIX}:user:{user_id}:sessions")
}

fn session_from_map(map: &HashMap<String, String>) -> Option<Session> {
    Some(Session {
        user_id: map.get("user_id")?.clone(),
        handle: map.get("handle")?.clone(),
        device: map
            .get("device")
            .cloned()
            .unwrap_or_else(|| "未知设备".to_string()),
        created_at: map.get("created_at")?.parse().ok()?,
        last_seen: map.get("last_seen")?.parse().ok()?,
    })
}

pub(super) struct RedisBackend {
    conn: ConnectionManager,
}

impl RedisBackend {
    pub(super) fn new(conn: ConnectionManager) -> Self {
        Self { conn }
    }

    pub(super) async fn create(&self, sid: &str, session: &Session) -> ApiResult<()> {
        let key = session_key(sid);
        let user_key = user_sessions_key(&session.user_id);
        let mut conn = self.conn.clone();
        let _: () = redis::pipe()
            .atomic()
            .cmd("HSET")
            .arg(&key)
            .arg("user_id")
            .arg(&session.user_id)
            .arg("handle")
            .arg(&session.handle)
            .arg("device")
            .arg(&session.device)
            .arg("created_at")
            .arg(session.created_at)
            .arg("last_seen")
            .arg(session.last_seen)
            .ignore()
            .cmd("EXPIRE")
            .arg(&key)
            .arg(SESSION_IDLE_SECS) // 空闲到期由 Redis TTL 兜底
            .ignore()
            .cmd("HSET")
            .arg(&user_key)
            .arg(&session.handle)
            .arg(sid)
            .ignore()
            .cmd("EXPIRE")
            .arg(&user_key)
            .arg(SESSION_MAX_SECS)
            .ignore()
            .query_async(&mut conn)
            .await
            .map_err(store_unavailable)?;
        Ok(())
    }

    pub(super) async fn touch(&self, sid: &str) -> ApiResult<Option<Session>> {
        let now = unix_now();
        let key = session_key(sid);
        let mut conn = self.conn.clone();
        let map: HashMap<String, String> = conn.hgetall(&key).await.map_err(store_unavailable)?;
        if map.is_empty() {
            return Ok(None);
        }

        let Some(mut session) = session_from_map(&map) else {
            // 脏数据：删掉，按未登录处理。
            let _: usize = conn.del(&key).await.map_err(store_unavailable)?;
            return Ok(None);
        };

        if !is_alive(&session, now) {
            let user_key = user_sessions_key(&session.user_id);
            let _: () = redis::pipe()
                .atomic()
                .cmd("DEL")
                .arg(&key)
                .ignore()
                .cmd("HDEL")
                .arg(&user_key)
                .arg(&session.handle)
                .ignore()
                .query_async(&mut conn)
                .await
                .map_err(store_unavailable)?;
            return Ok(None);
        }

        session.last_seen = now;
        let user_key = user_sessions_key(&session.user_id);
        let _: () = redis::pipe()
            .atomic()
            .cmd("HSET")
            .arg(&key)
            .arg("last_seen")
            .arg(now)
            .ignore()
            .cmd("EXPIRE")
            .arg(&key)
            .arg(SESSION_IDLE_SECS)
            .ignore()
            .cmd("EXPIRE")
            .arg(&user_key)
            .arg(SESSION_MAX_SECS)
            .ignore()
            .query_async(&mut conn)
            .await
            .map_err(store_unavailable)?;
        Ok(Some(session))
    }

    pub(super) async fn list_for_user(&self, user_id: &str) -> ApiResult<Vec<SessionInfo>> {
        let now = unix_now();
        let user_key = user_sessions_key(user_id);
        let mut conn = self.conn.clone();
        let entries: HashMap<String, String> =
            conn.hgetall(&user_key).await.map_err(store_unavailable)?;

        let mut sessions = Vec::new();
        let mut stale: Vec<(String, String)> = Vec::new();
        for (handle, sid) in entries {
            let map: HashMap<String, String> = conn
                .hgetall(session_key(&sid))
                .await
                .map_err(store_unavailable)?;
            match session_from_map(&map) {
                Some(s) if s.handle == handle && s.user_id == user_id && is_alive(&s, now) => {
                    sessions.push(info_of(&s));
                }
                _ => stale.push((handle, sid)),
            }
        }

        // 顺手清理已过期的索引，避免用户会话哈希无限增长。
        if !stale.is_empty() {
            let mut pipe = redis::pipe();
            pipe.atomic();
            for (handle, sid) in &stale {
                pipe.cmd("HDEL")
                    .arg(&user_key)
                    .arg(handle)
                    .ignore()
                    .cmd("DEL")
                    .arg(session_key(sid))
                    .ignore();
            }
            let _: () = pipe
                .query_async(&mut conn)
                .await
                .map_err(store_unavailable)?;
        }

        sessions.sort_by_key(|s| std::cmp::Reverse(s.last_seen));
        Ok(sessions)
    }

    pub(super) async fn revoke_owned(&self, handle: &str, user_id: &str) -> ApiResult<bool> {
        let user_key = user_sessions_key(user_id);
        let mut conn = self.conn.clone();
        let sid: Option<String> = conn
            .hget(&user_key, handle)
            .await
            .map_err(store_unavailable)?;
        let Some(sid) = sid else {
            return Ok(false);
        };

        let key = session_key(&sid);
        let map: HashMap<String, String> = conn.hgetall(&key).await.map_err(store_unavailable)?;
        let owned = session_from_map(&map)
            .map(|s| s.user_id == user_id && s.handle == handle)
            .unwrap_or(false);

        let mut pipe = redis::pipe();
        pipe.atomic()
            .cmd("HDEL")
            .arg(&user_key)
            .arg(handle)
            .ignore();
        if owned {
            pipe.cmd("DEL").arg(&key).ignore();
        }
        let _: () = pipe
            .query_async(&mut conn)
            .await
            .map_err(store_unavailable)?;
        Ok(owned)
    }

    pub(super) async fn revoke(&self, sid: &str) -> ApiResult<bool> {
        let key = session_key(sid);
        let mut conn = self.conn.clone();
        let map: HashMap<String, String> = conn.hgetall(&key).await.map_err(store_unavailable)?;
        let Some(session) = session_from_map(&map) else {
            let _: usize = conn.del(&key).await.map_err(store_unavailable)?;
            return Ok(false);
        };

        let user_key = user_sessions_key(&session.user_id);
        let _: () = redis::pipe()
            .atomic()
            .cmd("DEL")
            .arg(&key)
            .ignore()
            .cmd("HDEL")
            .arg(&user_key)
            .arg(&session.handle)
            .ignore()
            .query_async(&mut conn)
            .await
            .map_err(store_unavailable)?;
        Ok(true)
    }

    pub(super) async fn revoke_user(&self, user_id: &str) -> ApiResult<usize> {
        let user_key = user_sessions_key(user_id);
        let mut conn = self.conn.clone();
        let entries: HashMap<String, String> =
            conn.hgetall(&user_key).await.map_err(store_unavailable)?;
        if entries.is_empty() {
            return Ok(0);
        }

        let mut pipe = redis::pipe();
        pipe.atomic();
        for sid in entries.values() {
            pipe.cmd("DEL").arg(session_key(sid)).ignore();
        }
        pipe.cmd("DEL").arg(&user_key).ignore();
        let _: () = pipe
            .query_async(&mut conn)
            .await
            .map_err(store_unavailable)?;
        Ok(entries.len())
    }
}
