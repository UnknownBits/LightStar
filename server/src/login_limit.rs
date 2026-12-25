//! 登录失败限流（密码登录与通行密钥登录共用）。
//!
//! 按「账户」与「来源 IP」两个维度计数：
//! - 密码登录：账户维度以规范化邮箱哈希为键；
//! - 通行密钥登录：账户维度以凭证所属用户 ID 哈希为键（`passkey_user_key`），
//!   与密码登录键隔离，避免一种登录方式的失败误锁另一种方式；
//! - 15 分钟窗口内累计失败达到 5 次后开始锁定；
//! - 首次锁定 30 秒，之后每继续失败一次翻倍，最长 15 分钟；
//! - 配置 `REDIS_URL` 时计数存 Redis（多实例共享），否则退回进程内存；
//! - Redis 故障时放行登录（fail-open），避免限流组件拖垮认证入口。
//!
//! 未知邮箱同样计数：限流键由规范化后的邮箱派生，不查询账户是否存在，
//! 因此不能通过「是否被限流」反推某个邮箱是否注册过。

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use redis::aio::ConnectionManager;
use redis::AsyncCommands;
use sha2::{Digest, Sha256};

/// Redis key 前缀，避免与其他应用共用实例时冲突。
const KEY_PREFIX: &str = "lightstar:login:fail";
/// 失败计数窗口。
const WINDOW: Duration = Duration::from_secs(15 * 60);
/// 窗口内达到该次数后开始锁定。
const FREE_ATTEMPTS: u32 = 5;
/// 首次锁定时长；之后每次继续失败翻倍。
const BASE_LOCK_SECS: u64 = 30;
/// 单次锁定的上限。
const MAX_LOCK_SECS: u64 = 15 * 60;
/// 内存后端超过该条目数时顺手清理过期项，避免随机 IP 撑大内存。
const MEMORY_CLEANUP_THRESHOLD: usize = 1024;

#[derive(Clone)]
pub struct LoginLimiter {
    backend: Backend,
}

#[derive(Clone)]
enum Backend {
    Redis(ConnectionManager),
    Memory(Arc<Mutex<HashMap<String, MemoryEntry>>>),
}

#[derive(Debug, Clone)]
struct MemoryEntry {
    count: u32,
    window_start: Instant,
    locked_until: Option<Instant>,
}

impl LoginLimiter {
    /// 单实例开发默认值：进程重启后计数清空。
    pub fn memory() -> Self {
        Self {
            backend: Backend::Memory(Arc::new(Mutex::new(HashMap::new()))),
        }
    }

    /// 多实例共享计数；连接管理器内部会按需重连。
    pub fn redis(conn: ConnectionManager) -> Self {
        Self {
            backend: Backend::Redis(conn),
        }
    }

    pub fn backend_name(&self) -> &'static str {
        match self.backend {
            Backend::Redis(_) => "redis",
            Backend::Memory(_) => "memory",
        }
    }

    /// 返回剩余锁定秒数；未锁定时返回 `None`。
    ///
    /// 存储故障只记日志并放行：限流是附加保护，不应该在 Redis 抖动时
    /// 把所有正常用户挡在门外。
    pub async fn locked_for(&self, key: &str) -> Option<u64> {
        match &self.backend {
            Backend::Memory(entries) => {
                let mut entries = entries.lock().unwrap_or_else(|err| err.into_inner());
                let now = Instant::now();
                let mut expired = false;
                let mut remaining = None;

                if let Some(entry) = entries.get_mut(key) {
                    if let Some(until) = entry.locked_until {
                        if until > now {
                            remaining = Some(until.duration_since(now).as_secs().max(1));
                        } else {
                            entry.locked_until = None;
                        }
                    }
                    if now.duration_since(entry.window_start) >= WINDOW {
                        expired = true;
                    }
                }
                if expired {
                    entries.remove(key);
                }
                remaining
            }
            Backend::Redis(conn) => {
                let mut conn = conn.clone();
                match conn.ttl::<_, i64>(lock_key(key)).await {
                    Ok(ttl) if ttl > 0 => Some(ttl as u64),
                    Ok(_) => None,
                    Err(err) => {
                        tracing::error!(error = %err, "登录限流 Redis TTL 查询失败，暂时放行");
                        None
                    }
                }
            }
        }
    }

    /// 记录一次失败，返回本次触发的锁定秒数；`0` 表示尚未达到锁定阈值。
    pub async fn record_failure(&self, key: &str) -> u64 {
        match &self.backend {
            Backend::Memory(entries) => {
                let mut entries = entries.lock().unwrap_or_else(|err| err.into_inner());
                let now = Instant::now();

                if entries.len() > MEMORY_CLEANUP_THRESHOLD {
                    entries.retain(|_, entry| {
                        now.duration_since(entry.window_start) < WINDOW
                            || entry.locked_until.map(|until| until > now).unwrap_or(false)
                    });
                }

                let entry = entries
                    .entry(key.to_string())
                    .or_insert_with(|| MemoryEntry {
                        count: 0,
                        window_start: now,
                        locked_until: None,
                    });

                // 窗口已过：重新计数；仍有效的锁保留到自然到期。
                if now.duration_since(entry.window_start) >= WINDOW {
                    entry.count = 0;
                    entry.window_start = now;
                    if entry.locked_until.map(|until| until <= now).unwrap_or(true) {
                        entry.locked_until = None;
                    }
                }

                entry.count = entry.count.saturating_add(1);
                if entry.count < FREE_ATTEMPTS {
                    return 0;
                }

                let secs = lock_secs(entry.count);
                entry.locked_until = Some(now + Duration::from_secs(secs));
                secs
            }
            Backend::Redis(conn) => {
                let mut conn = conn.clone();
                let count: i64 = match conn.incr(key, 1i64).await {
                    Ok(count) => count,
                    Err(err) => {
                        tracing::error!(error = %err, "登录失败计数写入 Redis 失败，暂时放行");
                        return 0;
                    }
                };

                // 每次失败都续期窗口：持续攻击时计数不会因窗口滑动被重置。
                let expired: Result<bool, _> = conn.expire(key, WINDOW.as_secs() as i64).await;
                if let Err(err) = expired {
                    tracing::error!(error = %err, "登录失败计数设置过期时间失败");
                }

                let count = u32::try_from(count.max(0)).unwrap_or(u32::MAX);
                if count < FREE_ATTEMPTS {
                    return 0;
                }

                let secs = lock_secs(count);
                match conn.set_ex(lock_key(key), 1i64, secs).await {
                    Ok(()) => secs,
                    Err(err) => {
                        tracing::error!(error = %err, "登录锁定写入 Redis 失败，暂时放行");
                        0
                    }
                }
            }
        }
    }

    /// 登录成功后清除账户维度的失败计数与锁定。
    ///
    /// IP 维度故意不清：攻击者可能持有自己的有效账户，登录成功不能成为
    /// 重置来源 IP 计数的开关。
    pub async fn clear(&self, key: &str) {
        match &self.backend {
            Backend::Memory(entries) => {
                let mut entries = entries.lock().unwrap_or_else(|err| err.into_inner());
                entries.remove(key);
            }
            Backend::Redis(conn) => {
                let mut conn = conn.clone();
                let lock = lock_key(key);
                let deleted: Result<i64, _> = conn.del(&[key, lock.as_str()]).await;
                if let Err(err) = deleted {
                    tracing::error!(error = %err, "清除登录失败计数失败");
                }
            }
        }
    }
}

/// 账户维度：对邮箱做哈希，避免把明文邮箱写进 Redis key。
pub fn account_key(email: &str) -> String {
    let digest = Sha256::digest(email.as_bytes());
    format!("{KEY_PREFIX}:account:{}", URL_SAFE_NO_PAD.encode(digest))
}

/// IP 维度：IP 本身不是秘密，保留明文便于运维排查。
pub fn ip_key(ip: &str) -> String {
    format!("{KEY_PREFIX}:ip:{ip}")
}

/// 通行密钥账户维度：基于用户 ID 哈希，和邮箱登录的账户键分开，避免误共享锁定。
pub fn passkey_user_key(user_id: &str) -> String {
    let digest = Sha256::digest(user_id.as_bytes());
    format!(
        "{KEY_PREFIX}:passkey:user:{}",
        URL_SAFE_NO_PAD.encode(digest)
    )
}

fn lock_key(key: &str) -> String {
    format!("{key}:lock")
}

/// 第 5 次失败锁 30 秒，第 6 次 60 秒，第 7 次 120 秒……最多 15 分钟。
fn lock_secs(failures: u32) -> u64 {
    let extra = failures.saturating_sub(FREE_ATTEMPTS).min(5);
    BASE_LOCK_SECS
        .saturating_mul(1u64 << extra)
        .min(MAX_LOCK_SECS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn memory_limiter_locks_and_clears() {
        let limiter = LoginLimiter::memory();
        let key = account_key("user@example.com");

        for _ in 0..FREE_ATTEMPTS - 1 {
            assert_eq!(limiter.record_failure(&key).await, 0);
        }
        assert!(limiter.locked_for(&key).await.is_none());

        assert_eq!(limiter.record_failure(&key).await, BASE_LOCK_SECS);
        let remaining = limiter.locked_for(&key).await.expect("应已锁定");
        assert!(remaining > 0 && remaining <= BASE_LOCK_SECS);

        limiter.clear(&key).await;
        assert!(limiter.locked_for(&key).await.is_none());
        assert_eq!(
            limiter.record_failure(&key).await,
            0,
            "清除后必须重新从 0 计数"
        );
    }

    #[tokio::test]
    async fn memory_limiter_backoff_grows_and_caps() {
        let limiter = LoginLimiter::memory();
        let key = ip_key("203.0.113.7");

        for _ in 0..FREE_ATTEMPTS {
            limiter.record_failure(&key).await;
        }
        assert_eq!(
            limiter.record_failure(&key).await,
            BASE_LOCK_SECS * 2,
            "第 6 次失败应翻倍"
        );

        let mut last = 0;
        for _ in 0..20 {
            last = limiter.record_failure(&key).await;
        }
        assert_eq!(last, MAX_LOCK_SECS, "锁定时间必须有上限");
    }

    #[test]
    fn account_key_does_not_leak_email() {
        let key = account_key("alice@example.com");
        assert!(!key.contains("alice"));
        assert!(!key.contains("example.com"));
        assert_ne!(key, account_key("bob@example.com"));
    }

    #[test]
    fn passkey_user_key_does_not_leak_user_id_or_collide_with_email_key() {
        let key = passkey_user_key("11111111-2222-3333-4444-555555555555");
        assert!(!key.contains("11111111"));
        assert_ne!(key, account_key("11111111-2222-3333-4444-555555555555"));
        assert_ne!(key, passkey_user_key("other-user"));
    }

    /// 需要真实 Redis：
    /// `LIGHTSTAR_TEST_REDIS_URL=redis://... cargo test login_limit:: -- --nocapture`
    #[tokio::test]
    async fn redis_limiter_roundtrip() {
        let Ok(url) = std::env::var("LIGHTSTAR_TEST_REDIS_URL") else {
            eprintln!("跳过 Redis 测试：未设置 LIGHTSTAR_TEST_REDIS_URL");
            return;
        };
        let conn = crate::redis_conn::connect(&url)
            .await
            .expect("连接测试 Redis 失败");
        let limiter = LoginLimiter::redis(conn);
        let key = format!("{KEY_PREFIX}:test:{}", uuid::Uuid::new_v4());

        for _ in 0..FREE_ATTEMPTS - 1 {
            assert_eq!(limiter.record_failure(&key).await, 0);
        }
        assert_eq!(limiter.record_failure(&key).await, BASE_LOCK_SECS);
        assert!(limiter.locked_for(&key).await.is_some());

        limiter.clear(&key).await;
        assert!(limiter.locked_for(&key).await.is_none());
    }
}
