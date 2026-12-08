-- 方案 C：角色 + 个人权限覆盖 + token_version 即时吊销
-- 在 WorkBuddy 对话中逐条执行（DATABASE.md: 单次只支持一条语句，用 migrate 模式）

-- 1. app_users 增加角色字段
ALTER TABLE app_users ADD COLUMN IF NOT EXISTS role TEXT NOT NULL DEFAULT 'user';

-- 2. 约束角色取值
ALTER TABLE app_users ADD CONSTRAINT app_users_role_check CHECK (role IN ('user', 'moderator', 'admin'));

-- 3. token_version：权限变更时自增，使已签发的旧 token 立即失效
ALTER TABLE app_users ADD COLUMN IF NOT EXISTS token_version INTEGER NOT NULL DEFAULT 0;

-- 4. 个人级权限覆盖表（在角色基础上追加/回收特定权限）
CREATE TABLE IF NOT EXISTS user_permissions (
  user_id    TEXT NOT NULL,
  permission TEXT NOT NULL,
  effect     TEXT NOT NULL DEFAULT 'allow' CHECK (effect IN ('allow', 'deny')),
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  PRIMARY KEY (user_id, permission)
);

-- 5. 授权（与现有三张表一致，RLS 目前对 anon 全放行，真正鉴权在 Rust 服务端）
GRANT SELECT, INSERT, UPDATE, DELETE ON user_permissions TO anon, authenticated;

-- 6. 可选：把某个邮箱提升为管理员（把 your@email.com 替换成实际邮箱；在对话里用 write 模式执行）
-- UPDATE app_users SET role = 'admin' WHERE email = 'your@email.com';
