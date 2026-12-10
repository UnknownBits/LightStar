//! 服务端会话存储（BFF 模式）。
//!
//! 浏览器只持有一个不透明的会话 ID（HttpOnly Cookie），服务端据此查到用户。
//! 相比无状态 JWT，这里可以做到「删一行记录 = 立即吊销」。
//!
//! 目前是单实例内存实现，与 `FlowStore` 同一套模式。若将来要多实例部署，
//! 只需把 `SessionStore` 换成基于数据库/Redis 的实现，接口保持不变。

use std::collections::HashMap;
use std::time::{Duration, Instant};

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rand::RngCore;
use tokio::sync::Mutex;

/// 会话空闲多久后失效（每次请求滑动续期）。
pub const SESSION_IDLE_SECS: i64 = 7 * 24 * 60 * 60;
/// 会话绝对上限，避免「一直活跃 = 永不重新认证」。
pub const SESSION_MAX_SECS: i64 = 30 * 24 * 60 * 60;

const IDLE_TTL: Duration = Duration::from_secs(SESSION_IDLE_SECS as u64);
const MAX_TTL: Duration = Duration::from_secs(SESSION_MAX_SECS as u64);

#[derive(Debug, Clone)]
pub struct Session {
    pub user_id: String,
    created_at: Instant,
    last_seen: Instant,
}

/// 生成 32 字节随机会话 ID（base64url 无填充），不可预测。
pub fn new_session_id() -> String {
    let mut buf = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut buf);
    URL_SAFE_NO_PAD.encode(buf)
}

fn is_alive(session: &Session, now: Instant) -> bool {
    now.duration_since(session.last_seen) < IDLE_TTL
        && now.duration_since(session.created_at) < MAX_TTL
}

pub struct SessionStore {
    inner: Mutex<HashMap<String, Session>>,
}

impl SessionStore {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(HashMap::new()),
        }
    }

    /// 为用户建立会话。顺手清理已失效的记录，避免内存无限增长。
    pub async fn create(&self, sid: &str, user_id: &str) {
        let now = Instant::now();
        let mut map = self.inner.lock().await;
        map.retain(|_, s| is_alive(s, now));
        map.insert(
            sid.to_string(),
            Session {
                user_id: user_id.to_string(),
                created_at: now,
                last_seen: now,
            },
        );
    }

    /// 命中即滑动续期；失效会话不会返回。
    pub async fn touch(&self, sid: &str) -> Option<Session> {
        let now = Instant::now();
        let mut map = self.inner.lock().await;
        map.retain(|_, s| is_alive(s, now));
        map.get_mut(sid).map(|session| {
            session.last_seen = now;
            session.clone()
        })
    }

    /// 注销单个会话（普通登出）。
    pub async fn revoke(&self, sid: &str) -> bool {
        self.inner.lock().await.remove(sid).is_some()
    }

    /// 注销该用户的所有会话（改邮箱、删除账户等安全事件）。
    pub async fn revoke_user(&self, user_id: &str) -> usize {
        let mut map = self.inner.lock().await;
        let before = map.len();
        map.retain(|_, s| s.user_id != user_id);
        before - map.len()
    }
}

impl Default for SessionStore {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn create_touch_revoke() {
        let store = SessionStore::new();
        let sid = new_session_id();
        store.create(&sid, "user-1").await;

        assert_eq!(
            store.touch(&sid).await.map(|s| s.user_id),
            Some("user-1".into())
        );
        assert!(store.revoke(&sid).await);
        assert!(store.touch(&sid).await.is_none(), "注销后必须立刻失效");
    }

    #[tokio::test]
    async fn revoke_user_kills_all_sessions() {
        let store = SessionStore::new();
        store.create("a", "user-1").await;
        store.create("b", "user-1").await;
        store.create("c", "user-2").await;

        assert_eq!(store.revoke_user("user-1").await, 2);
        assert!(store.touch("a").await.is_none());
        assert!(store.touch("b").await.is_none());
        assert!(store.touch("c").await.is_some(), "其他用户不受影响");
    }

    #[test]
    fn session_ids_are_unique() {
        let a = new_session_id();
        let b = new_session_id();
        assert_ne!(a, b);
        assert!(!a.contains('='), "base64url 无填充");
    }
}
