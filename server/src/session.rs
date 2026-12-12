//! 服务端会话存储（BFF 模式）。
//!
//! 浏览器只持有一个不透明的会话 ID（HttpOnly Cookie），服务端据此查到用户。
//! 相比无状态 JWT，这里可以做到「删一行记录 = 立即吊销」。
//!
//! 目前是单实例内存实现，与 `FlowStore` 同一套模式。若将来要多实例部署，
//! 只需把 `SessionStore` 换成基于数据库/Redis 的实现，接口保持不变
//! （create / touch / list_for_user / revoke / revoke_owned / revoke_user）。

use std::collections::HashMap;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rand::RngCore;
use serde::Serialize;
use tokio::sync::Mutex;

/// 会话空闲多久后失效（每次请求滑动续期）。
pub const SESSION_IDLE_SECS: i64 = 7 * 24 * 60 * 60;
/// 会话绝对上限，避免「一直活跃 = 永不重新认证」。
pub const SESSION_MAX_SECS: i64 = 30 * 24 * 60 * 60;

#[derive(Debug, Clone)]
pub struct Session {
    pub user_id: String,
    /// 对外展示/管理用的公开句柄，与 Cookie 中的会话 ID 不同。
    pub handle: String,
    /// 创建会话时从 User-Agent 解析出的设备描述。
    pub device: String,
    created_at: i64,
    last_seen: i64,
}

/// 会话列表中的一项，供前端「我的设备」卡片展示。
#[derive(Debug, Clone, Serialize)]
pub struct SessionInfo {
    pub id: String,
    pub device: String,
    pub created_at: i64,
    pub last_seen: i64,
}

/// 生成 32 字节随机会话 ID（base64url 无填充），不可预测。
pub fn new_session_id() -> String {
    let mut buf = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut buf);
    URL_SAFE_NO_PAD.encode(buf)
}

/// 生成 12 字节公开句柄（base64url 无填充），用于设备管理接口。
fn new_handle() -> String {
    let mut buf = [0u8; 12];
    rand::rngs::OsRng.fill_bytes(&mut buf);
    URL_SAFE_NO_PAD.encode(buf)
}

fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn is_alive(session: &Session, now: i64) -> bool {
    now.saturating_sub(session.last_seen) < SESSION_IDLE_SECS
        && now.saturating_sub(session.created_at) < SESSION_MAX_SECS
}

fn info_of(session: &Session) -> SessionInfo {
    SessionInfo {
        id: session.handle.clone(),
        device: session.device.clone(),
        created_at: session.created_at,
        last_seen: session.last_seen,
    }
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
    pub async fn create(&self, sid: &str, user_id: &str, device: &str) {
        let now = unix_now();
        let mut map = self.inner.lock().await;
        map.retain(|_, s| is_alive(s, now));
        map.insert(
            sid.to_string(),
            Session {
                user_id: user_id.to_string(),
                handle: new_handle(),
                device: device.to_string(),
                created_at: now,
                last_seen: now,
            },
        );
    }

    /// 命中即滑动续期；失效会话不会返回。
    pub async fn touch(&self, sid: &str) -> Option<Session> {
        let now = unix_now();
        let mut map = self.inner.lock().await;
        map.retain(|_, s| is_alive(s, now));
        map.get_mut(sid).map(|session| {
            session.last_seen = now;
            session.clone()
        })
    }

    /// 列出某个用户当前所有有效会话，最近活跃的排在前面。
    pub async fn list_for_user(&self, user_id: &str) -> Vec<SessionInfo> {
        let now = unix_now();
        let mut map = self.inner.lock().await;
        map.retain(|_, s| is_alive(s, now));

        let mut sessions: Vec<SessionInfo> = map
            .values()
            .filter(|s| s.user_id == user_id)
            .map(info_of)
            .collect();
        sessions.sort_by_key(|s| std::cmp::Reverse(s.last_seen));
        sessions
    }

    /// 吊销某个用户拥有的指定会话；不能操作其他用户的会话。
    pub async fn revoke_owned(&self, handle: &str, user_id: &str) -> bool {
        let mut map = self.inner.lock().await;
        let target = map
            .iter()
            .find(|(_, s)| s.user_id == user_id && s.handle == handle)
            .map(|(sid, _)| sid.clone());
        match target {
            Some(sid) => map.remove(&sid).is_some(),
            None => false,
        }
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
        store.create(&sid, "user-1", "Chrome · Windows").await;

        let session = store.touch(&sid).await.expect("会话应存在");
        assert_eq!(session.user_id, "user-1");
        assert_eq!(session.device, "Chrome · Windows");
        assert!(!session.handle.is_empty(), "必须生成公开句柄");

        assert!(store.revoke(&sid).await);
        assert!(store.touch(&sid).await.is_none(), "注销后必须立刻失效");
    }

    #[tokio::test]
    async fn list_and_revoke_owned() {
        let store = SessionStore::new();
        store.create("a", "user-1", "Chrome · Windows").await;
        store.create("b", "user-1", "Safari · macOS").await;
        store.create("c", "user-2", "Firefox · Linux").await;

        let mine = store.list_for_user("user-1").await;
        assert_eq!(mine.len(), 2);
        assert!(mine.iter().all(|s| s.device.contains('·')));

        let other = store.list_for_user("user-2").await;
        assert_eq!(other.len(), 1);
        let handle = other[0].id.clone();

        assert!(
            !store.revoke_owned(&handle, "user-1").await,
            "不能吊销其他用户的会话"
        );
        assert!(store.revoke_owned(&handle, "user-2").await);
        assert!(store.touch("c").await.is_none());
        assert_eq!(store.list_for_user("user-1").await.len(), 2);
    }

    #[tokio::test]
    async fn revoke_user_kills_all_sessions() {
        let store = SessionStore::new();
        store.create("a", "user-1", "Chrome · Windows").await;
        store.create("b", "user-1", "Safari · macOS").await;
        store.create("c", "user-2", "Firefox · Linux").await;

        assert_eq!(store.revoke_user("user-1").await, 2);
        assert!(store.touch("a").await.is_none());
        assert!(store.touch("b").await.is_none());
        assert!(store.touch("c").await.is_some(), "其他用户不受影响");
    }

    #[test]
    fn handles_are_unique() {
        assert_ne!(new_handle(), new_handle());
    }

    #[test]
    fn session_ids_are_unique() {
        let a = new_session_id();
        let b = new_session_id();
        assert_ne!(a, b);
        assert!(!a.contains('='), "base64url 无填充");
    }
}
