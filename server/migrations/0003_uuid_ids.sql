-- 0003: 用户相关 ID 由 TEXT 改为原生 UUID。
--
-- 保留 TEXT 语义的字段（不要改）：
--   user_passkeys.id    —— WebAuthn credential ID 是 base64url 字节串，不是 UUID
--   audit_logs.actor_id / target_id —— 审计是松散事件记录，target 可能是凭证 ID
--   user_notes.id       —— 自增整数，无需改
--
-- Rust 侧继续用 String 承载这些 ID（要跨 HTTP / Redis 边界），
-- SQL 里通过 $n::uuid 写入、col::text 读出，见 repo.rs。

-- 1) 先解除外键，否则 PostgreSQL 不允许改被引列类型。
ALTER TABLE user_passkeys DROP CONSTRAINT IF EXISTS user_passkeys_user_id_fkey;
ALTER TABLE user_notes DROP CONSTRAINT IF EXISTS user_notes_owner_id_fkey;

-- 2) 转换列类型。旧的 UUID 字符串可以直接 ::uuid；
--    若有非法值，迁移会在这里失败并中止，避免静默丢数据。
ALTER TABLE app_users ALTER COLUMN id TYPE UUID USING id::uuid;
ALTER TABLE user_passkeys ALTER COLUMN user_id TYPE UUID USING user_id::uuid;
ALTER TABLE user_notes ALTER COLUMN owner_id TYPE UUID USING owner_id::uuid;

-- 3) 让数据库也能生成默认 UUID（应用仍会显式传 ID）。
ALTER TABLE app_users ALTER COLUMN id SET DEFAULT gen_random_uuid();

-- 4) 恢复级联外键。
ALTER TABLE user_passkeys
    ADD CONSTRAINT user_passkeys_user_id_fkey
    FOREIGN KEY (user_id) REFERENCES app_users(id) ON DELETE CASCADE;

ALTER TABLE user_notes
    ADD CONSTRAINT user_notes_owner_id_fkey
    FOREIGN KEY (owner_id) REFERENCES app_users(id) ON DELETE CASCADE;
