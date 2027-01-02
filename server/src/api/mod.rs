//! HTTP 处理函数，按功能拆分。
//!
//! 路由集中在 `main.rs`；这里重新导出各模块的处理函数，
//! 让 `api::login` 这类路径保持稳定，调用方无需关心文件布局。

mod account;
mod audit;
mod common;
mod email;
mod follows;
mod friends;
mod misc;
mod notes;
mod oauth;
mod passkeys;
mod permissions;
mod post_categories;
mod post_comments;
mod posts;

pub use account::{
    delete_me, list_sessions, login, logout, me, register, revoke_session, update_me,
};
pub use audit::list_audit_logs;
pub use email::{get_mail_settings, send_code, send_test_mail, update_mail_settings, verify_code};
pub use follows::{follow_status, follow_user, list_followers, list_following, unfollow_user};
pub use friends::{
    accept_friend_request, block_user, cancel_friend_request, create_friend_request,
    decline_friend_request, friend_status, friend_summary, get_friend_settings, list_friend_blocks,
    list_friend_requests, list_friends, remove_friend, unblock_user, update_friend_settings,
};
pub use misc::{health, list_users, user_profile};
pub use notes::{create_note, delete_note, list_notes, stats, update_note};
pub use oauth::{get_oauth_settings, update_oauth_settings};
pub use passkeys::{
    delete_passkey, list_passkeys, passkey_login_begin, passkey_login_finish,
    passkey_register_begin, passkey_register_finish,
};
pub use permissions::{
    catalog as permission_catalog, delete_user_overrides as clear_user_authorization,
    get_user as get_user_authorization, put_user as set_user_authorization,
};
pub use post_categories::{
    create as create_post_category, list_admin as list_admin_post_categories,
    list_public as list_post_categories, update as update_post_category,
};
pub use post_comments::{create_comment, delete_comment, list_comments, moderate_comment};
pub use posts::{
    create_post, delete_post, get_post, list_admin_posts, list_my_posts, list_posts, moderate_post,
    update_post,
};
