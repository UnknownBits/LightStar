//! 服务端会话存储（BFF 模式）。
//!
//! 浏览器只持有一个不透明的会话 ID（HttpOnly Cookie），服务端据此查到用户。
//! 相比无状态 JWT，这里可以做到「删一行记录 = 立即吊销」。
//!
//! 支持两种后端：
//! - `SessionStore::new()`：进程内存，单实例开发默认值，重启即掉线。
//! - `SessionStore::redis(conn)`：Redis，多实例共享、重启不掉线。
//!
//! 两者对外接口一致：create / touch / list_for_user / revoke / revoke_owned / revoke_user。

mod memory;
mod redis;

use ::redis::aio::ConnectionManager;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rand::RngCore;
use serde::Serialize;

use crate::error::ApiResult;
use memory::MemoryBackend;
use redis::RedisBackend;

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

enum Backend {
    Memory(MemoryBackend),
    Redis(RedisBackend),
}

pub struct SessionStore {
    backend: Backend,
}

impl SessionStore {
    /// 单实例内存后端，适合本地开发；后端重启会清空所有登录态。
    pub fn new() -> Self {
        Self {
            backend: Backend::Memory(MemoryBackend::new()),
        }
    }

    /// Redis 后端：多实例共享、重启不掉线。
    ///
    /// 连接应由 `redis_conn::connect` 建立并验活；连接失败会直接报错
    /// （而不是静默退回内存），避免生产环境「以为开了共享会话、
    /// 实际每台机器各存一份」的隐蔽故障。
    pub fn redis(conn: ConnectionManager) -> Self {
        Self {
            backend: Backend::Redis(RedisBackend::new(conn)),
        }
    }

    pub fn backend_name(&self) -> &'static str {
        match self.backend {
            Backend::Memory(_) => "memory",
            Backend::Redis(_) => "redis",
        }
    }

    /// 为用户建立会话。
    pub async fn create(&self, sid: &str, user_id: &str, device: &str) -> ApiResult<()> {
        let now = unix_now();
        let session = Session {
            user_id: user_id.to_string(),
            handle: new_handle(),
            device: device.to_string(),
            created_at: now,
            last_seen: now,
        };

        match &self.backend {
            Backend::Memory(memory) => {
                memory.create(sid, session).await;
                Ok(())
            }
            Backend::Redis(redis) => redis.create(sid, &session).await,
        }
    }

    /// 命中即滑动续期；失效会话不会返回。
    ///
    /// 返回 `Err` 表示会话存储本身不可用（例如 Redis 断连），
    /// 调用方应回 503 而不是 401，避免把基础设施故障误报成「登录过期」。
    pub async fn touch(&self, sid: &str) -> ApiResult<Option<Session>> {
        match &self.backend {
            Backend::Memory(memory) => Ok(memory.touch(sid).await),
            Backend::Redis(redis) => redis.touch(sid).await,
        }
    }

    /// 列出某个用户当前所有有效会话，最近活跃的排在前面。
    pub async fn list_for_user(&self, user_id: &str) -> ApiResult<Vec<SessionInfo>> {
        match &self.backend {
            Backend::Memory(memory) => Ok(memory.list_for_user(user_id).await),
            Backend::Redis(redis) => redis.list_for_user(user_id).await,
        }
    }

    /// 吊销某个用户拥有的指定会话；不能操作其他用户的会话。
    pub async fn revoke_owned(&self, handle: &str, user_id: &str) -> ApiResult<bool> {
        match &self.backend {
            Backend::Memory(memory) => Ok(memory.revoke_owned(handle, user_id).await),
            Backend::Redis(redis) => redis.revoke_owned(handle, user_id).await,
        }
    }

    /// 注销单个会话（普通登出）。
    pub async fn revoke(&self, sid: &str) -> ApiResult<bool> {
        match &self.backend {
            Backend::Memory(memory) => Ok(memory.revoke(sid).await),
            Backend::Redis(redis) => redis.revoke(sid).await,
        }
    }

    /// 注销该用户的所有会话（改邮箱、删除账户等安全事件）。
    pub async fn revoke_user(&self, user_id: &str) -> ApiResult<usize> {
        match &self.backend {
            Backend::Memory(memory) => Ok(memory.revoke_user(user_id).await),
            Backend::Redis(redis) => redis.revoke_user(user_id).await,
        }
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
        store
            .create(&sid, "user-1", "Chrome · Windows")
            .await
            .unwrap();

        let session = store.touch(&sid).await.unwrap().expect("会话应存在");
        assert_eq!(session.user_id, "user-1");
        assert_eq!(session.device, "Chrome · Windows");
        assert!(!session.handle.is_empty(), "必须生成公开句柄");

        assert!(store.revoke(&sid).await.unwrap());
        assert!(
            store.touch(&sid).await.unwrap().is_none(),
            "注销后必须立刻失效"
        );
    }

    #[tokio::test]
    async fn list_and_revoke_owned() {
        let store = SessionStore::new();
        store
            .create("a", "user-1", "Chrome · Windows")
            .await
            .unwrap();
        store.create("b", "user-1", "Safari · macOS").await.unwrap();
        store
            .create("c", "user-2", "Firefox · Linux")
            .await
            .unwrap();

        let mine = store.list_for_user("user-1").await.unwrap();
        assert_eq!(mine.len(), 2);
        assert!(mine.iter().all(|s| s.device.contains('·')));

        let other = store.list_for_user("user-2").await.unwrap();
        assert_eq!(other.len(), 1);
        let handle = other[0].id.clone();

        assert!(
            !store.revoke_owned(&handle, "user-1").await.unwrap(),
            "不能吊销其他用户的会话"
        );
        assert!(store.revoke_owned(&handle, "user-2").await.unwrap());
        assert!(store.touch("c").await.unwrap().is_none());
        assert_eq!(store.list_for_user("user-1").await.unwrap().len(), 2);
    }

    #[tokio::test]
    async fn revoke_user_kills_all_sessions() {
        let store = SessionStore::new();
        store
            .create("a", "user-1", "Chrome · Windows")
            .await
            .unwrap();
        store.create("b", "user-1", "Safari · macOS").await.unwrap();
        store
            .create("c", "user-2", "Firefox · Linux")
            .await
            .unwrap();

        assert_eq!(store.revoke_user("user-1").await.unwrap(), 2);
        assert!(store.touch("a").await.unwrap().is_none());
        assert!(store.touch("b").await.unwrap().is_none());
        assert!(
            store.touch("c").await.unwrap().is_some(),
            "其他用户不受影响"
        );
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

    /// 需要真实 Redis 的集成测试：
    /// `LIGHTSTAR_TEST_REDIS_URL=redis://127.0.0.1:6379 cargo test`
    #[tokio::test]
    async fn redis_backend_roundtrip() {
        let Ok(url) = std::env::var("LIGHTSTAR_TEST_REDIS_URL") else {
            eprintln!("跳过 Redis 测试：未设置 LIGHTSTAR_TEST_REDIS_URL");
            return;
        };
        let store = SessionStore::redis(
            crate::redis_conn::connect(&url)
                .await
                .expect("连接测试 Redis 失败"),
        );
        assert_eq!(store.backend_name(), "redis");

        let user = format!("test-user-{}", new_session_id());
        let sid = new_session_id();
        let other_sid = new_session_id();
        let other_user = format!("test-user-{}", new_session_id());

        store.create(&sid, &user, "Chrome · Windows").await.unwrap();
        store
            .create(&other_sid, &user, "Safari · macOS")
            .await
            .unwrap();
        store
            .create("shared-check", &other_user, "Firefox · Linux")
            .await
            .unwrap();

        let session = store.touch(&sid).await.unwrap().expect("会话应存在");
        assert_eq!(session.user_id, user);

        let mine = store.list_for_user(&user).await.unwrap();
        assert_eq!(mine.len(), 2);
        assert!(mine.iter().any(|s| s.device == "Chrome · Windows"));

        // 用另一台「实例」读取同一份 Redis，模拟多实例共享。
        let second = SessionStore::redis(
            crate::redis_conn::connect(&url)
                .await
                .expect("连接测试 Redis 失败"),
        );
        assert!(second.touch(&sid).await.unwrap().is_some());

        let target = mine
            .iter()
            .find(|s| s.device == "Safari · macOS")
            .expect("应找到另一台设备")
            .id
            .clone();
        assert!(
            !second.revoke_owned(&target, &other_user).await.unwrap(),
            "不能吊销其他用户的会话"
        );
        assert!(second.revoke_owned(&target, &user).await.unwrap());
        assert!(store.touch(&other_sid).await.unwrap().is_none());
        assert_eq!(store.list_for_user(&user).await.unwrap().len(), 1);

        assert_eq!(store.revoke_user(&user).await.unwrap(), 1);
        assert!(store.touch(&sid).await.unwrap().is_none());
        assert_eq!(store.revoke_user(&other_user).await.unwrap(), 1);
        assert!(store.touch("shared-check").await.unwrap().is_none());
    }
}
