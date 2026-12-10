use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::sync::Mutex;

use crate::db::Db;
use crate::session::SessionStore;

/// 一次进行中的 WebAuthn 流程。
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

struct Entry {
    created_at: Instant,
    state: FlowState,
}

/// 挑战暂存在内存里（5 分钟过期、一次性消费），不落库。
pub struct FlowStore {
    inner: Mutex<HashMap<String, Entry>>,
    ttl: Duration,
}

impl FlowStore {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(HashMap::new()),
            ttl: Duration::from_secs(300),
        }
    }

    pub async fn put(&self, id: String, state: FlowState) {
        let mut map = self.inner.lock().await;
        let now = Instant::now();
        map.retain(|_, e| now.duration_since(e.created_at) < self.ttl);
        map.insert(
            id,
            Entry {
                created_at: now,
                state,
            },
        );
    }

    pub async fn take(&self, id: &str) -> Option<FlowState> {
        let mut map = self.inner.lock().await;
        let now = Instant::now();
        map.retain(|_, e| now.duration_since(e.created_at) < self.ttl);
        map.remove(id).map(|e| e.state)
    }
}

#[derive(Clone)]
pub struct AppState {
    pub db: Db,
    pub flows: Arc<FlowStore>,
    /// 登录会话：删掉一条记录即等于立即吊销该登录。
    pub sessions: Arc<SessionStore>,
    pub cookie_secure: bool,
    pub rp_id: String,
    pub rp_name: String,
    pub allowed_origins: Vec<String>,
}
