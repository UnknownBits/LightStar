//! WebAuthn 一次性挑战存储。
//!
//! 挑战 5 分钟过期、只能消费一次。内存后端适合单实例开发；
//! 配置 Redis 后挑战可跨实例共享，负载均衡不需要粘性会话。

use std::collections::HashMap;
use std::time::{Duration, Instant};

use axum::http::StatusCode;
use redis::aio::ConnectionManager;
use redis::AsyncCommands;
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

use crate::error::{ApiError, ApiResult};

/// 挑战有效期（秒）。
pub const FLOW_TTL_SECS: u64 = 300;

const KEY_PREFIX: &str = "lightstar:webauthn";

/// 一次进行中的 WebAuthn 流程。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FlowState {
    Register {
        user_id: String,
        challenge: String,
    },
    Authenticate {
        user_id: String,
        challenge: String,
    },
    /// 发现式登录：不绑定邮箱/用户，由浏览器展示该站点可用的通行密钥。
    DiscoverAuthenticate {
        challenge: String,
    },
}

fn flow_key(id: &str) -> String {
    format!("{KEY_PREFIX}:{id}")
}

fn store_unavailable(err: redis::RedisError) -> ApiError {
    tracing::error!(error = %err, "Redis WebAuthn 挑战操作失败");
    ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "flow_store_unavailable",
        "登录服务暂时不可用，请稍后重试",
    )
}

// ---------------------------------------------------------------- 内存后端

struct Entry {
    created_at: Instant,
    state: FlowState,
}

struct MemoryBackend {
    inner: Mutex<HashMap<String, Entry>>,
    ttl: Duration,
}

impl MemoryBackend {
    fn new() -> Self {
        Self {
            inner: Mutex::new(HashMap::new()),
            ttl: Duration::from_secs(FLOW_TTL_SECS),
        }
    }
}

// ---------------------------------------------------------------- Redis 后端

struct RedisBackend {
    conn: ConnectionManager,
}

// ---------------------------------------------------------------- 统一入口

enum Backend {
    Memory(MemoryBackend),
    Redis(RedisBackend),
}

pub struct FlowStore {
    backend: Backend,
}

impl FlowStore {
    /// 单实例内存后端，适合本地开发。
    pub fn new() -> Self {
        Self {
            backend: Backend::Memory(MemoryBackend::new()),
        }
    }

    /// Redis 后端：多实例共享挑战，重启不丢进行中的流程。
    pub fn redis(conn: ConnectionManager) -> Self {
        Self {
            backend: Backend::Redis(RedisBackend { conn }),
        }
    }

    pub fn backend_name(&self) -> &'static str {
        match self.backend {
            Backend::Memory(_) => "memory",
            Backend::Redis(_) => "redis",
        }
    }

    /// 保存挑战；同 ID 会覆盖（流程 ID 使用随机 UUID，不会冲突）。
    pub async fn put(&self, id: String, state: FlowState) -> ApiResult<()> {
        match &self.backend {
            Backend::Memory(memory) => {
                let mut map = memory.inner.lock().await;
                let now = Instant::now();
                map.retain(|_, entry| now.duration_since(entry.created_at) < memory.ttl);
                map.insert(
                    id,
                    Entry {
                        created_at: now,
                        state,
                    },
                );
            }
            Backend::Redis(redis) => {
                let payload = serde_json::to_string(&state).map_err(|err| {
                    ApiError::internal(format!("序列化 WebAuthn 流程失败：{err}"))
                })?;
                let mut conn = redis.conn.clone();
                redis::cmd("SET")
                    .arg(flow_key(&id))
                    .arg(payload)
                    .arg("EX")
                    .arg(FLOW_TTL_SECS)
                    .query_async::<()>(&mut conn)
                    .await
                    .map_err(store_unavailable)?;
            }
        }
        Ok(())
    }

    /// 取出并删除挑战（一次性消费）。
    ///
    /// 返回 `Err` 表示存储本身不可用，调用方应回 503，而不是把
    /// 基础设施故障误报成「流程已过期」。
    pub async fn take(&self, id: &str) -> ApiResult<Option<FlowState>> {
        match &self.backend {
            Backend::Memory(memory) => {
                let mut map = memory.inner.lock().await;
                let now = Instant::now();
                map.retain(|_, entry| now.duration_since(entry.created_at) < memory.ttl);
                Ok(map.remove(id).map(|entry| entry.state))
            }
            Backend::Redis(redis) => {
                let mut conn = redis.conn.clone();
                let payload: Option<String> = conn
                    .get_del(flow_key(id))
                    .await
                    .map_err(store_unavailable)?;
                let Some(payload) = payload else {
                    return Ok(None);
                };
                match serde_json::from_str(&payload) {
                    Ok(state) => Ok(Some(state)),
                    Err(err) => {
                        // 脏数据按过期处理，避免攻击者用损坏的值反复试探。
                        tracing::warn!(%err, "丢弃损坏的 WebAuthn 挑战");
                        Ok(None)
                    }
                }
            }
        }
    }
}

impl Default for FlowStore {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn memory_flow_is_one_time() {
        let store = FlowStore::new();
        let id = "flow-1".to_string();
        store
            .put(
                id.clone(),
                FlowState::Register {
                    user_id: "user-1".to_string(),
                    challenge: "challenge-1".to_string(),
                },
            )
            .await
            .unwrap();

        match store.take(&id).await.unwrap().expect("流程应存在") {
            FlowState::Register { user_id, challenge } => {
                assert_eq!(user_id, "user-1");
                assert_eq!(challenge, "challenge-1");
            }
            other => panic!("流程类型不匹配：{other:?}"),
        }
        assert!(store.take(&id).await.unwrap().is_none(), "挑战只能消费一次");
    }

    /// 需要真实 Redis 的集成测试：
    /// `LIGHTSTAR_TEST_REDIS_URL=redis://127.0.0.1:6379 cargo test`
    #[tokio::test]
    async fn redis_flow_is_shared_and_one_time() {
        let Ok(url) = std::env::var("LIGHTSTAR_TEST_REDIS_URL") else {
            eprintln!("跳过 Redis 测试：未设置 LIGHTSTAR_TEST_REDIS_URL");
            return;
        };
        let conn = crate::redis_conn::connect(&url)
            .await
            .expect("连接测试 Redis 失败");
        let store = FlowStore::redis(conn.clone());
        assert_eq!(store.backend_name(), "redis");

        let id = format!("test-flow-{}", uuid::Uuid::new_v4());
        store
            .put(
                id.clone(),
                FlowState::DiscoverAuthenticate {
                    challenge: "discover-challenge".to_string(),
                },
            )
            .await
            .unwrap();

        // 挑战必须带 5 分钟 TTL，过期的流程不会永久占用 Redis。
        let mut probe = conn.clone();
        let ttl: i64 = redis::cmd("TTL")
            .arg(flow_key(&id))
            .query_async(&mut probe)
            .await
            .unwrap();
        assert!(
            (1..=FLOW_TTL_SECS as i64).contains(&ttl),
            "挑战 TTL 异常：{ttl}"
        );

        // 用另一个实例读取同一份 Redis，模拟负载均衡后的另一台机器。
        let second = FlowStore::redis(conn);
        match second.take(&id).await.unwrap().expect("流程应存在") {
            FlowState::DiscoverAuthenticate { challenge } => {
                assert_eq!(challenge, "discover-challenge");
            }
            other => panic!("流程类型不匹配：{other:?}"),
        }
        assert!(store.take(&id).await.unwrap().is_none(), "挑战只能消费一次");
    }
}
