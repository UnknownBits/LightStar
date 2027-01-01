-- 账户状态：启用 / 未验证 / 禁用。
--
-- 迁移前的历史账户一律视为已启用；之后新注册的账户由代码显式写入
-- 'unverified'，数据库默认值也保持为最保守的 'unverified'。
ALTER TABLE app_users
    ADD COLUMN IF NOT EXISTS status TEXT;

UPDATE app_users
SET status = 'active'
WHERE status IS NULL;

ALTER TABLE app_users
    ALTER COLUMN status SET DEFAULT 'unverified',
    ALTER COLUMN status SET NOT NULL;

ALTER TABLE app_users
    DROP CONSTRAINT IF EXISTS app_users_status_check;

ALTER TABLE app_users
    ADD CONSTRAINT app_users_status_check
        CHECK (status IN ('active', 'unverified', 'disabled'));
