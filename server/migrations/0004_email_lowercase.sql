-- 0004: 邮箱大小写归一化，在数据库层兜底。
--
-- 应用层（api/account.rs、api/passkeys.rs）已经把邮箱 trim + to_lowercase，
-- 但数据库层此前只有大小写敏感的普通唯一索引，绕过应用层的写入（直接 SQL、
-- 导入脚本、未来的后台）可能写入 'A@x.com' 造成幽灵账户。
--
-- 本迁移：
--   1) 把已有混合大小写数据统一转成小写（先删旧唯一约束，避免转换中途冲突）；
--   2) 加 CHECK (email = lower(email)) 约束，拒绝今后任何非小写邮箱；
--   3) 用 lower(email) 表达式唯一索引替代原 email 唯一索引。
-- 脚本是幂等的：可重复执行，便于 sqlx 记录迁移时与手工执行过的库保持一致。

-- 1) 删除旧的、大小写敏感的唯一约束（它带着同名唯一索引）。
ALTER TABLE app_users DROP CONSTRAINT IF EXISTS app_users_email_key;

-- 2) 归一化已有数据。
UPDATE app_users SET email = lower(email) WHERE email <> lower(email);

-- 3) 约束：email 必须已是小写且无前后空白。
--    PostgreSQL 的 ADD CONSTRAINT 没有 IF NOT EXISTS，用 DO 块做幂等保护。
DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint WHERE conname = 'app_users_email_lower_check'
    ) THEN
        ALTER TABLE app_users
            ADD CONSTRAINT app_users_email_lower_check
            CHECK (email = lower(email) AND email = btrim(email));
    END IF;
END $$;
ALTER TABLE app_users VALIDATE CONSTRAINT app_users_email_lower_check;

-- 4) 真正大小写无关的唯一性：表达式唯一索引。
CREATE UNIQUE INDEX IF NOT EXISTS app_users_email_lower_key ON app_users (lower(email));
