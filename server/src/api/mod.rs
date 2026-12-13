//! HTTP 处理函数，按功能拆分。
//!
//! 路由集中在 `main.rs`；这里重新导出各模块的处理函数，
//! 让 `api::login` 这类路径保持稳定，调用方无需关心文件布局。

mod account;
mod common;
mod email;
mod misc;
mod notes;
mod passkeys;
mod permissions;

pub use account::{
    delete_me, list_sessions, login, logout, me, register, revoke_session, update_me,
};
pub use email::{get_mail_settings, send_code, send_test_mail, update_mail_settings, verify_code};
pub use misc::{health, list_users, user_profile};
pub use notes::{create_note, delete_note, list_notes, stats, update_note};
pub use passkeys::{
    delete_passkey, list_passkeys, passkey_login_begin, passkey_login_finish,
    passkey_register_begin, passkey_register_finish,
};
pub use permissions::{
    catalog as permission_catalog, delete_user_overrides as clear_user_authorization,
    get_user as get_user_authorization, put_user as set_user_authorization,
};
