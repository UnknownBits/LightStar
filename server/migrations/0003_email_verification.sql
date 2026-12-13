-- 邮箱验证 + 邮件通道配置 + 管理员标记。

ALTER TABLE app_users
    ADD COLUMN IF NOT EXISTS is_admin BOOLEAN NOT NULL DEFAULT FALSE,
    ADD COLUMN IF NOT EXISTS email_verified_at TIMESTAMPTZ;

-- 旧账户在迁移 0002 中已被置为 active，视为已验证；新账户由代码写入 unverified。
UPDATE app_users SET email_verified_at = created_at
WHERE status = 'active' AND email_verified_at IS NULL;

-- 验证码只存 Argon2 哈希；明文只出现在邮件与一次性内存里。
CREATE TABLE IF NOT EXISTS email_verifications (
    id          BIGSERIAL PRIMARY KEY,
    user_id     UUID   NOT NULL REFERENCES app_users(id) ON DELETE CASCADE,
    email       TEXT   NOT NULL,
    code_hash   TEXT   NOT NULL,
    attempts    SMALLINT NOT NULL DEFAULT 0,
    expires_at  TIMESTAMPTZ NOT NULL,
    consumed_at TIMESTAMPTZ,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS email_verifications_user_idx
    ON email_verifications (user_id, created_at DESC);
CREATE INDEX IF NOT EXISTS email_verifications_expires_idx
    ON email_verifications (expires_at);

-- 邮件通道单例配置。密钥字段存的是 v1:<nonce>:<ciphertext>，
-- 用服务端 MAIL_SETTINGS_KEY 解密；接口永不返回明文。
CREATE TABLE IF NOT EXISTS mail_settings (
    id                SMALLINT PRIMARY KEY DEFAULT 1 CHECK (id = 1),
    provider          TEXT    NOT NULL DEFAULT 'smtp'
                       CHECK (provider IN ('smtp', 'api')),
    enabled           BOOLEAN NOT NULL DEFAULT FALSE,
    from_name          TEXT    NOT NULL DEFAULT 'LightStar',
    from_email         TEXT    NOT NULL DEFAULT '',
    smtp_host          TEXT,
    smtp_port          INTEGER,
    smtp_tls           TEXT    NOT NULL DEFAULT 'starttls'
                       CHECK (smtp_tls IN ('starttls', 'implicit', 'none')),
    smtp_username      TEXT,
    smtp_password_enc  TEXT,
    api_url            TEXT,
    api_key_enc        TEXT,
    api_body_template  TEXT,
    updated_at         TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_by         UUID REFERENCES app_users(id) ON DELETE SET NULL
);
INSERT INTO mail_settings (id) VALUES (1) ON CONFLICT (id) DO NOTHING;
