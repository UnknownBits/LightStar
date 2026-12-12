-- LightStar 唯一基线迁移：建库结构（空库初始化用）。
--
-- 这里直接写最终形态，不保留历史中间步骤（旧库曾经历 TEXT->UUID、
-- 公钥 TEXT->BYTEA、email 大小写归一化，那些转换只在升级已有库时才需要）。
--
-- 设计要点：
--   * 用户 ID 用原生 UUID；Rust 侧用 String 承载，SQL 里 $n::uuid / col::text 转换。
--   * user_passkeys.id 是 WebAuthn credential ID（base64url 字节串），保持 TEXT。
--   * 公钥以 COSE_Key 原始字节 BYTEA 存储，算法单独存 alg 列。
--   * email 强制小写且无空白，并用 lower(email) 表达式唯一索引兜底。

-- ---------------------------------------------------------------- 用户
CREATE TABLE IF NOT EXISTS app_users (
    id            UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    email         TEXT NOT NULL,
    display_name  TEXT NOT NULL,
    password_hash TEXT,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    last_login_at TIMESTAMPTZ,

    CONSTRAINT app_users_email_lower_check
        CHECK (email = lower(email) AND email = btrim(email))
);

-- 真正大小写无关的唯一性：表达式唯一索引（替代普通 email 唯一索引）。
CREATE UNIQUE INDEX IF NOT EXISTS app_users_email_lower_key ON app_users (lower(email));

-- ---------------------------------------------------------------- 通行密钥
CREATE TABLE IF NOT EXISTS user_passkeys (
    id              TEXT PRIMARY KEY,
    user_id         UUID NOT NULL REFERENCES app_users(id) ON DELETE CASCADE,
    label           TEXT NOT NULL,
    public_key      BYTEA NOT NULL,           -- COSE_Key 原始 CBOR 字节
    alg             SMALLINT NOT NULL DEFAULT -7,  -- -7=ES256, -257=RS256
    sign_count      BIGINT NOT NULL DEFAULT 0,
    transports      TEXT,
    aaguid          UUID,                     -- NULL 表示认证器未提供型号
    backup_eligible BOOLEAN,
    backup_state    BOOLEAN,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    last_used_at    TIMESTAMPTZ
);

CREATE INDEX IF NOT EXISTS user_passkeys_user_id_idx ON user_passkeys (user_id);

-- ---------------------------------------------------------------- 笔记
CREATE TABLE IF NOT EXISTS user_notes (
    id         BIGSERIAL PRIMARY KEY,
    owner_id   UUID NOT NULL REFERENCES app_users(id) ON DELETE CASCADE,
    title      TEXT NOT NULL,
    content   TEXT NOT NULL DEFAULT '',
    pinned     BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS user_notes_owner_idx
    ON user_notes (owner_id, pinned DESC, updated_at DESC);

-- ---------------------------------------------------------------- 审计日志
CREATE TABLE IF NOT EXISTS audit_logs (
    id         BIGSERIAL PRIMARY KEY,
    actor_id   TEXT,                      -- 系统行为可为 NULL
    event      TEXT NOT NULL,             -- passkey_registered / passkey_deleted / ...
    target_id  TEXT,                      -- 凭证 ID / 目标用户 ID 等
    detail     JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS audit_logs_actor_idx ON audit_logs (actor_id, created_at DESC);
CREATE INDEX IF NOT EXISTS audit_logs_event_idx ON audit_logs (event, created_at DESC);
