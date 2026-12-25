use std::sync::Arc;

use crate::db::Db;
use crate::flow::FlowStore;
use crate::login_limit::LoginLimiter;
use crate::mailer::Mailer;
use crate::session::SessionStore;

#[derive(Clone)]
pub struct AppState {
    pub db: Db,
    pub flows: Arc<FlowStore>,
    /// 登录会话：删掉一条记录即等于立即吊销该登录。
    pub sessions: Arc<SessionStore>,
    /// 登录失败限流（密码与通行密钥）；按账户/用户与来源 IP 双维度计数。
    pub login_limiter: LoginLimiter,
    /// 帖子与评论写入限流；按用户固定窗口计数。
    pub content_limiter: crate::content_limit::ContentLimiter,
    pub cookie_secure: bool,
    /// 邮件发送器；None 表示未配置凭据，此时验证码只写日志（开发环境）或返回 503（生产）。
    pub mailer: Option<Arc<Mailer>>,
    /// 用于解密 mail_settings 中的密钥字段；None 时无法保存/读取密文。
    pub mail_settings_key: Option<[u8; 32]>,
    pub rp_id: String,
    pub rp_name: String,
    pub allowed_origins: Vec<String>,
}
