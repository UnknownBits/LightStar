//! 进程内存会话后端：仅适合单实例开发，重启即掉线。

use std::collections::HashMap;

use tokio::sync::Mutex;

use super::{info_of, is_alive, unix_now, Session, SessionInfo};

pub(super) struct MemoryBackend {
    inner: Mutex<HashMap<String, Session>>,
}

impl MemoryBackend {
    pub(super) fn new() -> Self {
        Self {
            inner: Mutex::new(HashMap::new()),
        }
    }

    pub(super) async fn create(&self, sid: &str, session: Session) {
        let now = unix_now();
        let mut map = self.inner.lock().await;
        map.retain(|_, s| is_alive(s, now));
        map.insert(sid.to_string(), session);
    }

    pub(super) async fn touch(&self, sid: &str) -> Option<Session> {
        let now = unix_now();
        let mut map = self.inner.lock().await;
        map.retain(|_, s| is_alive(s, now));
        map.get_mut(sid).and_then(|session| {
            if !is_alive(session, now) {
                return None;
            }
            session.last_seen = now;
            Some(session.clone())
        })
    }

    pub(super) async fn list_for_user(&self, user_id: &str) -> Vec<SessionInfo> {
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

    pub(super) async fn revoke_owned(&self, handle: &str, user_id: &str) -> bool {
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

    pub(super) async fn revoke(&self, sid: &str) -> bool {
        self.inner.lock().await.remove(sid).is_some()
    }

    pub(super) async fn revoke_user(&self, user_id: &str) -> usize {
        let mut map = self.inner.lock().await;
        let before = map.len();
        map.retain(|_, s| s.user_id != user_id);
        before - map.len()
    }
}
