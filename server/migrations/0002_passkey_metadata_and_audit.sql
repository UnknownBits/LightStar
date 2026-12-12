-- 0002: 通行密钥二进制公钥、认证器元数据、审计日志。
--
-- 1) public_key 由 TEXT(JSON + base64) 改为 BYTEA，算法拆成独立列 alg；
-- 2) 新增 aaguid / backup_eligible / backup_state，为风控与设备管理留数据；
-- 3) 新增 audit_logs，记录凭证注册与删除等安全事件。

-- ---------------------------------------------------------------- 通行密钥

ALTER TABLE user_passkeys ADD COLUMN IF NOT EXISTS public_key_bytes BYTEA;
ALTER TABLE user_passkeys ADD COLUMN IF NOT EXISTS alg SMALLINT NOT NULL DEFAULT -7;
ALTER TABLE user_passkeys ADD COLUMN IF NOT EXISTS aaguid UUID;
ALTER TABLE user_passkeys ADD COLUMN IF NOT EXISTS backup_eligible BOOLEAN;
ALTER TABLE user_passkeys ADD COLUMN IF NOT EXISTS backup_state BOOLEAN;

-- 旧数据形如 {"cose":"<标准 base64>","alg":-7}：解出原始 COSE 字节。
-- 形状不符的行保持 NULL，由后面的检查中止迁移，避免静默丢数据。
UPDATE user_passkeys
SET public_key_bytes = decode(public_key::jsonb ->> 'cose', 'base64'),
    alg = COALESCE((public_key::jsonb ->> 'alg')::smallint, alg)
WHERE public_key LIKE '{%'
  AND public_key_bytes IS NULL;

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM user_passkeys WHERE public_key_bytes IS NULL) THEN
        RAISE EXCEPTION '存在无法转换为二进制的 public_key，迁移中止';
    END IF;
END $$;

ALTER TABLE user_passkeys DROP COLUMN public_key;
ALTER TABLE user_passkeys RENAME COLUMN public_key_bytes TO public_key;
ALTER TABLE user_passkeys ALTER COLUMN public_key SET NOT NULL;

-- ---------------------------------------------------------------- 审计日志

CREATE TABLE IF NOT EXISTS audit_logs (
    id         BIGSERIAL PRIMARY KEY,
    -- 操作者；系统行为可为 NULL（例如后续的自动清理）
    actor_id   TEXT,
    -- 事件名：passkey_registered / passkey_deleted / ...
    event      TEXT NOT NULL,
    -- 受影响对象：凭证 ID、目标用户 ID 等
    target_id  TEXT,
    detail     JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS audit_logs_actor_idx ON audit_logs (actor_id, created_at DESC);
CREATE INDEX IF NOT EXISTS audit_logs_event_idx ON audit_logs (event, created_at DESC);
