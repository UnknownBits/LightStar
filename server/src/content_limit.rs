//! 帖子 / 评论写入限流（按用户固定窗口）。
//!
//! - 配置 `REDIS_URL` 时计数存 Redis，多实例共享；否则退回进程内存；
//! - 超过窗口上限返回剩余等待秒数，由接口转成 429 + `Retry-After`；
//! - Redis 故障时记错误日志并放行（fail-open）：限流是附加保护，
//!   不能因为计数存储抖动把全部正常内容写入挡在门外。

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use redis::aio::ConnectionManager;

/// Redis key 前缀。
const KEY_PREFIX: &str = "lightstar:content";
/// 内存后端超过该条目数时顺手清理过期项，避免键空间无限增长。
const MEMORY_CLEANUP_THRESHOLD: usize = 1024;

/// Redis 原子固定窗口：
/// 返回 0 表示放行；返回剩余毫秒数表示已超限。
const REDIS_SCRIPT: &str = r#"
local limit = tonumber(ARGV[1])
local window = tonumber(ARGV[2])
local current = tonumber(redis.call('GET', KEYS[1]) or '0')
if current >= limit then
    local ttl = redis.call('PTTL', KEYS[1])
    if ttl < 0 then
        ttl = window
        redis.call('PEXPIRE', KEYS[1], window)
    end
    return ttl
end
local next = redis.call('INCR', KEYS[1])
if next == 1 or redis.call('PTTL', KEYS[1]) < 0 then
    redis.call('PEXPIRE', KEYS[1], window)
end
return 0
"#;

#[derive(Clone)]
pub struct ContentLimiter {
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
    reset_at: Instant,
}

impl ContentLimiter {
    /// 单实例开发默认值：进程重启后计数清空。
    pub fn memory() -> Self {
        Self {
            backend: Backend::Memory(Arc::new(Mutex::new(HashMap::new()))),
        }
    }

    /// 多实例共享计数。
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

    /// 尝试消耗一次配额。成功返回 `Ok(())`，超限返回需要等待的秒数。
    pub async fn check(&self, key: &str, limit: u32, window: Duration) -> Result<(), u64> {
        let window_ms = i64::try_from(window.as_millis()).unwrap_or(i64::MAX).max(1);
        match &self.backend {
            Backend::Memory(entries) => {
                let mut entries = entries.lock().unwrap_or_else(|err| err.into_inner());
                let now = Instant::now();
                if entries.len() > MEMORY_CLEANUP_THRESHOLD {
                    entries.retain(|_, entry| entry.reset_at > now);
                }

                let entry = entries
                    .entry(key.to_string())
                    .or_insert_with(|| MemoryEntry {
                        count: 0,
                        reset_at: now + window,
                    });
                if now >= entry.reset_at {
                    entry.count = 0;
                    entry.reset_at = now + window;
                }
                if entry.count >= limit {
                    let remaining_ms = entry.reset_at.saturating_duration_since(now).as_millis();
                    let secs = (remaining_ms.min(u64::MAX as u128) as u64).div_ceil(1000);
                    return Err(secs.max(1));
                }
                entry.count = entry.count.saturating_add(1);
                Ok(())
            }
            Backend::Redis(conn) => {
                let mut conn = conn.clone();
                let script = redis::Script::new(REDIS_SCRIPT);
                let ttl_ms: i64 = script
                    .key(key)
                    .arg(i64::from(limit))
                    .arg(window_ms)
                    .invoke_async(&mut conn)
                    .await
                    .map_err(|err| {
                        tracing::error!(error = %err, key, "内容限流 Redis 调用失败，暂时放行");
                    })
                    .unwrap_or(0);
                if ttl_ms > 0 {
                    let ms = ttl_ms as u64;
                    Err(ms.div_ceil(1000).max(1))
                } else {
                    Ok(())
                }
            }
        }
    }
}

/// 按用户与动作类型构造计数键（scope 例如 `post` / `comment`）。
pub fn user_key(scope: &str, user_id: &str) -> String {
    format!("{KEY_PREFIX}:{scope}:{user_id}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn memory_limiter_allows_up_to_limit_then_reports_retry_after() {
        let limiter = ContentLimiter::memory();
        let key = user_key("post", "00000000-0000-0000-0000-000000000001");
        let window = Duration::from_secs(60);

        for _ in 0..3 {
            assert!(limiter.check(&key, 3, window).await.is_ok());
        }
        let retry = limiter.check(&key, 3, window).await.unwrap_err();
        assert!((1..=60).contains(&retry));
        assert!(retry > 0);

        // 不同用户 / 动作互不影响。
        assert!(limiter
            .check(
                &user_key("comment", "00000000-0000-0000-0000-000000000001"),
                3,
                window
            )
            .await
            .is_ok());
        assert!(limiter
            .check(
                &user_key("post", "00000000-0000-0000-0000-000000000002"),
                3,
                window
            )
            .await
            .is_ok());
    }

    #[tokio::test]
    async fn memory_limiter_resets_after_window() {
        let limiter = ContentLimiter::memory();
        let key = user_key("comment", "00000000-0000-0000-0000-000000000009");
        let window = Duration::from_millis(30);

        assert!(limiter.check(&key, 1, window).await.is_ok());
        assert!(limiter.check(&key, 1, window).await.is_err());
        tokio::time::sleep(Duration::from_millis(45)).await;
        assert!(limiter.check(&key, 1, window).await.is_ok());
    }

    /// 需要真实 Redis：
    /// `LIGHTSTAR_TEST_REDIS_URL=redis://... cargo test content_limit:: -- --nocapture`
    #[tokio::test]
    async fn redis_limiter_roundtrip() {
        let Ok(url) = std::env::var("LIGHTSTAR_TEST_REDIS_URL") else {
            eprintln!("跳过 Redis 测试：未设置 LIGHTSTAR_TEST_REDIS_URL");
            return;
        };
        let conn = crate::redis_conn::connect(&url)
            .await
            .expect("连接测试 Redis 失败");
        let mut cleanup = conn.clone();
        let limiter = ContentLimiter::redis(conn);
        let key = user_key("test", &uuid::Uuid::new_v4().to_string());
        let window = Duration::from_secs(60);

        for _ in 0..2 {
            assert!(limiter.check(&key, 2, window).await.is_ok());
        }
        let retry = limiter.check(&key, 2, window).await.unwrap_err();
        assert!((1..=60).contains(&retry));

        let _: () = redis::cmd("DEL")
            .arg(&key)
            .query_async(&mut cleanup)
            .await
            .unwrap();
    }
}
