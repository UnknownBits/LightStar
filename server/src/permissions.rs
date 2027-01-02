//! 授权：权限常量、角色层级与有效权限计算。
//!
//! 权限标识必须与 `migrations/` 中写入 `permission_catalog` 的权限名保持一致；
//! 写接口只接受目录中存在的权限名，避免出现"配了但不生效"的幽灵权限。

use serde::{Deserialize, Serialize};

/// 查看用户列表（不含邮箱）。
pub const USER_READ: &str = "user:read";
/// 在用户列表中查看邮箱。
pub const USER_EMAIL_READ: &str = "user:email:read";
/// 修改其他用户的角色。
pub const USER_ROLE_UPDATE: &str = "user:role:update";
/// 修改其他用户的个人权限。
pub const USER_PERMISSION_UPDATE: &str = "user:permission:update";
/// 查看邮件发送通道配置。
pub const MAIL_SETTINGS_READ: &str = "mail:settings:read";
/// 修改邮件发送通道配置。
pub const MAIL_SETTINGS_WRITE: &str = "mail:settings:write";
/// 发送测试邮件。
pub const MAIL_TEST: &str = "mail:test";
/// 查看第三方登录（OAuth）配置。
pub const OAUTH_SETTINGS_READ: &str = "oauth:settings:read";
/// 修改第三方登录（OAuth）配置。
pub const OAUTH_SETTINGS_WRITE: &str = "oauth:settings:write";
/// 发布、编辑自己的帖子与发表评论。
pub const POST_CREATE: &str = "post:create";
/// 在要求 `post:announce` 的板块（如公告）发帖。
#[allow(dead_code)]
pub const POST_ANNOUNCE: &str = "post:announce";
/// 管理全部帖子与评论：置顶、精华、锁定、隐藏、恢复、删除。
pub const POST_MODERATE: &str = "post:moderate";
/// 管理帖子板块。
pub const POST_CATEGORY_MANAGE: &str = "post:category:manage";
/// 查看安全审计日志（只读）。
pub const AUDIT_READ: &str = "audit:read";
/// 使用好友功能：好友申请、好友管理、黑名单与好友设置。
pub const FRIEND_MANAGE: &str = "friend:manage";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    User,
    Moderator,
    Admin,
    Super,
}

impl Role {
    pub fn from_db(value: &str) -> Self {
        match value {
            "super" => Self::Super,
            "admin" => Self::Admin,
            "moderator" => Self::Moderator,
            _ => Self::User,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Moderator => "moderator",
            Self::Admin => "admin",
            Self::Super => "super",
        }
    }

    pub fn rank(self) -> i32 {
        match self {
            Self::User => 10,
            Self::Moderator => 20,
            Self::Admin => 30,
            Self::Super => 40,
        }
    }
}

/// 合并角色授权与个人覆盖，得到最终权限集合。
///
/// 规则：`(角色继承授权 ∪ 个人 allow) − 个人 deny`，deny 无条件优先。
/// 结果排序后返回，保证同一输入总得到同一输出，便于测试与展示。
pub fn effective_permissions(
    role_permissions: &[String],
    allows: &[String],
    denies: &[String],
) -> Vec<String> {
    let mut effective: Vec<String> = Vec::new();
    for permission in role_permissions.iter().chain(allows.iter()) {
        if !denies.iter().any(|denied| denied == permission)
            && !effective.iter().any(|existing| existing == permission)
        {
            effective.push(permission.clone());
        }
    }
    effective.sort();
    effective
}

/// 角色在层级上是否严格低于另一个角色。
pub fn is_strictly_lower(target: Role, actor: Role) -> bool {
    target.rank() < actor.rank()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn perms(values: &[&str]) -> Vec<String> {
        values.iter().map(|v| v.to_string()).collect()
    }

    #[test]
    fn deny_beats_role_and_allow() {
        let result = effective_permissions(
            &perms(&[USER_READ, MAIL_TEST]),
            &perms(&[USER_EMAIL_READ]),
            &perms(&[USER_READ]),
        );
        assert!(
            !result.contains(&USER_READ.to_string()),
            "个人 deny 必须能回收角色权限"
        );
        assert!(result.contains(&USER_EMAIL_READ.to_string()));
        assert!(result.contains(&MAIL_TEST.to_string()));
    }

    #[test]
    fn allow_adds_but_cannot_override_deny() {
        let result = effective_permissions(
            &perms(&[USER_READ]),
            &perms(&[USER_EMAIL_READ, MAIL_SETTINGS_WRITE]),
            &perms(&[MAIL_SETTINGS_WRITE]),
        );
        assert!(result.contains(&USER_EMAIL_READ.to_string()));
        assert!(!result.contains(&MAIL_SETTINGS_WRITE.to_string()));
    }

    #[test]
    fn duplicates_collapse_and_order_is_stable() {
        let a = effective_permissions(&perms(&[USER_READ]), &perms(&[USER_READ]), &[]);
        let b = effective_permissions(&perms(&[USER_READ, USER_READ]), &[], &[]);
        assert_eq!(a, b);
        assert_eq!(a, vec![USER_READ.to_string()]);
    }

    #[test]
    fn unknown_role_falls_back_to_least_privilege() {
        assert_eq!(Role::from_db("super"), Role::Super);
        assert_eq!(Role::from_db("admin"), Role::Admin);
        assert_eq!(Role::from_db("moderator"), Role::Moderator);
        assert_eq!(Role::from_db("user"), Role::User);
        assert_eq!(Role::from_db("root"), Role::User);
    }

    #[test]
    fn ranks_are_ordered_and_super_is_untouchable_by_lower_roles() {
        assert!(Role::User.rank() < Role::Moderator.rank());
        assert!(Role::Moderator.rank() < Role::Admin.rank());
        assert!(Role::Admin.rank() < Role::Super.rank());
        // admin 不能操作 super，super 也不能操作自己（同 rank）
        assert!(!is_strictly_lower(Role::Super, Role::Admin));
        assert!(!is_strictly_lower(Role::Super, Role::Super));
        assert!(is_strictly_lower(Role::Admin, Role::Super));
    }
}
