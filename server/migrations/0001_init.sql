-- LightStar 初始表结构。
-- 时间统一存 timestamptz，读取时再转成前端使用的 ISO 8601 字符串。

CREATE TABLE IF NOT EXISTS app_users (
    id            TEXT PRIMARY KEY,
    email         TEXT NOT NULL UNIQUE,
    display_name  TEXT NOT NULL,
    password_hash TEXT,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    last_login_at TIMESTAMPTZ
);

CREATE TABLE IF NOT EXISTS user_passkeys (
    id           TEXT PRIMARY KEY,
    user_id      TEXT NOT NULL REFERENCES app_users(id) ON DELETE CASCADE,
    label        TEXT NOT NULL,
    public_key   TEXT NOT NULL,
    sign_count   BIGINT NOT NULL DEFAULT 0,
    transports   TEXT,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    last_used_at TIMESTAMPTZ
);

CREATE INDEX IF NOT EXISTS user_passkeys_user_id_idx
    ON user_passkeys (user_id);

CREATE TABLE IF NOT EXISTS user_notes (
    id         BIGSERIAL PRIMARY KEY,
    owner_id   TEXT NOT NULL REFERENCES app_users(id) ON DELETE CASCADE,
    title      TEXT NOT NULL,
    content    TEXT NOT NULL DEFAULT '',
    pinned     BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS user_notes_owner_idx
    ON user_notes (owner_id, pinned DESC, updated_at DESC);
