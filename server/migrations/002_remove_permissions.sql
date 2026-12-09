-- 完全移除权限架构（方案 C 的回退）
-- 在 WorkBuddy 对话中逐条执行（migrate 模式，单次一条语句）

-- 1. 删除个人权限覆盖表
DROP TABLE IF EXISTS user_permissions;

-- 2. 移除 app_users 的角色列（含约束）
ALTER TABLE app_users DROP CONSTRAINT IF EXISTS app_users_role_check;
ALTER TABLE app_users DROP COLUMN IF EXISTS role;

-- 3. 移除 app_users 的 token_version 列
ALTER TABLE app_users DROP COLUMN IF EXISTS token_version;

-- 说明：以上语句不影响 app_users / user_passkeys / user_notes 的业务数据。
