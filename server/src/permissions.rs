//! 方案 C 的权限模型：角色 + 个人权限覆盖。
//! 角色是基础权限集；user_permissions 表做个人级 allow/deny 覆盖。

use serde::{Deserialize, Serialize};

pub const ROLE_USER: &str = "user";
pub const ROLE_MODERATOR: &str = "moderator";
pub const ROLE_ADMIN: &str = "admin";

/// 权限字符串：资源:动作:范围
pub const PERMISSION_NOTE_READ: &str = "note:read";
pub const PERMISSION_NOTE_WRITE_ANY: &str = "note:write:any";
pub const PERMISSION_PASSKEY_MANAGE_ANY: &str = "passkey:manage:any";
pub const PERMISSION_USER_BAN: &str = "user:ban";
pub const PERMISSION_USER_SET_ROLE: &str = "user:set_role";
pub const PERMISSION_CONSOLE_ACCESS: &str = "console:access";
pub const PERMISSION_ADMIN_PANEL: &str = "admin:panel";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    #[default]
    User,
    Moderator,
    Admin,
}

impl Role {
    pub fn from_str(value: &str) -> Self {
        match value {
            ROLE_ADMIN => Role::Admin,
            ROLE_MODERATOR => Role::Moderator,
            _ => Role::User,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Role::User => ROLE_USER,
            Role::Moderator => ROLE_MODERATOR,
            Role::Admin => ROLE_ADMIN,
        }
    }

    /// 角色自带的基础权限。
    pub fn base_permissions(self) -> &'static [&'static str] {
        match self {
            Role::User => &[PERMISSION_CONSOLE_ACCESS],
            Role::Moderator => &[
                PERMISSION_CONSOLE_ACCESS,
                PERMISSION_NOTE_READ,
                PERMISSION_NOTE_WRITE_ANY,
                PERMISSION_PASSKEY_MANAGE_ANY,
            ],
            Role::Admin => &[
                PERMISSION_CONSOLE_ACCESS,
                PERMISSION_NOTE_READ,
                PERMISSION_NOTE_WRITE_ANY,
                PERMISSION_PASSKEY_MANAGE_ANY,
                PERMISSION_USER_BAN,
                PERMISSION_USER_SET_ROLE,
                PERMISSION_ADMIN_PANEL,
            ],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PermissionOverride {
    pub permission: String,
    pub effect: OverrideEffect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OverrideEffect {
    Allow,
    Deny,
}

/// 把角色基础权限与个人覆盖合并成最终权限集合。
/// deny 优先于 allow（个人 deny 可以回收角色自带的权限）。
pub fn effective_permissions(role: Role, overrides: &[PermissionOverride]) -> Vec<String> {
    let mut granted: Vec<String> = role
        .base_permissions()
        .iter()
        .map(|p| (*p).to_string())
        .collect();

    for item in overrides {
        match item.effect {
            OverrideEffect::Allow => {
                if !granted.contains(&item.permission) {
                    granted.push(item.permission.clone());
                }
            }
            OverrideEffect::Deny => {
                granted.retain(|p| p != &item.permission);
            }
        }
    }

    granted
}

pub fn has_permission<S: AsRef<str>>(permissions: &[S], permission: &str) -> bool {
    permissions.iter().any(|p| p.as_ref() == permission)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn role_base_permissions() {
        assert!(has_permission(
            Role::User.base_permissions(),
            PERMISSION_CONSOLE_ACCESS
        ));
        assert!(!has_permission(
            Role::User.base_permissions(),
            PERMISSION_ADMIN_PANEL
        ));
        assert!(has_permission(
            Role::Admin.base_permissions(),
            PERMISSION_ADMIN_PANEL
        ));
    }

    #[test]
    fn override_allows_and_denies() {
        let overrides = vec![
            PermissionOverride {
                permission: PERMISSION_NOTE_WRITE_ANY.into(),
                effect: OverrideEffect::Allow,
            },
            PermissionOverride {
                permission: PERMISSION_CONSOLE_ACCESS.into(),
                effect: OverrideEffect::Deny,
            },
        ];
        let perms = effective_permissions(Role::User, &overrides);
        assert!(has_permission(&perms, PERMISSION_NOTE_WRITE_ANY));
        assert!(!has_permission(&perms, PERMISSION_CONSOLE_ACCESS));
    }
}
