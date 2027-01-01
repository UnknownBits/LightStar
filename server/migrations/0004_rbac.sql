-- 0004: 重建授权模型（RBAC）。
--
-- 取代原先 app_users.is_admin 这个布尔值：
--   permission_catalog        权限清单（唯一事实源，杜绝"幽灵权限"）
--   roles                     角色与层级（rank 越小越基础）
--   role_permissions          角色授予的权限
--   user_roles                用户当前角色（单角色）
--   user_permission_overrides 个人级 allow / deny 覆盖（deny 恒胜）
--
-- 有效权限 = (本角色及所有更低层级角色的授权 ∪ 个人 allow) − 个人 deny

CREATE TABLE IF NOT EXISTS permission_catalog (
    permission  TEXT PRIMARY KEY,
    description TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS roles (
    name TEXT PRIMARY KEY,
    -- 层级：数值越小越基础。高 rank 继承低 rank 的全部权限。
    rank INT  NOT NULL UNIQUE
);

CREATE TABLE IF NOT EXISTS role_permissions (
    role       TEXT NOT NULL REFERENCES roles(name) ON DELETE CASCADE,
    permission TEXT NOT NULL REFERENCES permission_catalog(permission) ON DELETE CASCADE,
    PRIMARY KEY (role, permission)
);

CREATE TABLE IF NOT EXISTS user_roles (
    -- 单角色模型：一个用户同时只有一个角色，主键天然保证。
    user_id UUID PRIMARY KEY REFERENCES app_users(id) ON DELETE CASCADE,
    role    TEXT NOT NULL REFERENCES roles(name)
);

-- 系统最多只能有一个 super 根账户。
CREATE UNIQUE INDEX IF NOT EXISTS user_roles_single_super
    ON user_roles (role) WHERE role = 'super';

CREATE TABLE IF NOT EXISTS user_permission_overrides (
    user_id    UUID NOT NULL REFERENCES app_users(id) ON DELETE CASCADE,
    permission TEXT NOT NULL REFERENCES permission_catalog(permission) ON DELETE CASCADE,
    effect     TEXT NOT NULL CHECK (effect IN ('allow', 'deny')),
    PRIMARY KEY (user_id, permission)
);

CREATE INDEX IF NOT EXISTS user_permission_overrides_user_idx
    ON user_permission_overrides (user_id);

-- ---------------------------------------------------------------- 种子数据

INSERT INTO permission_catalog (permission, description) VALUES
    ('user:read',              '查看用户列表（不含邮箱）'),
    ('user:email:read',        '在用户列表中查看邮箱'),
    ('user:role:update',       '修改其他用户的角色'),
    ('user:permission:update', '修改其他用户的个人权限'),
    ('mail:settings:read',     '查看邮件发送通道配置'),
    ('mail:settings:write',    '修改邮件发送通道配置'),
    ('mail:test',              '发送测试邮件')
ON CONFLICT (permission) DO NOTHING;

INSERT INTO roles (name, rank) VALUES
    ('user',      10),
    ('moderator', 20),
    ('admin',     30),
    ('super',     40)
ON CONFLICT (name) DO NOTHING;

-- 按层级继承：admin 自动拥有 moderator 的 user:read，super 继承全部，
-- 因此这里只需登记各自"新增"的权限。
INSERT INTO role_permissions (role, permission) VALUES
    ('moderator', 'user:read'),
    ('admin',     'user:email:read'),
    ('admin',     'user:role:update'),
    ('admin',     'user:permission:update'),
    ('admin',     'mail:settings:read'),
    ('admin',     'mail:settings:write'),
    ('admin',     'mail:test')
ON CONFLICT (role, permission) DO NOTHING;

-- ---------------------------------------------------------------- 数据回填

-- 原 is_admin = TRUE 的账户迁移为 admin；其余保持默认 user（不入表）。
INSERT INTO user_roles (user_id, role)
SELECT id, 'admin' FROM app_users WHERE is_admin
ON CONFLICT (user_id) DO NOTHING;

ALTER TABLE app_users DROP COLUMN IF EXISTS is_admin;
