use std::sync::Arc;

use crate::db::Db;
use crate::flow::FlowStore;
use crate::session::SessionStore;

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
