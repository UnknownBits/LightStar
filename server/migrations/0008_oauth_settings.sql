-- 0008: 第三方登录（OAuth）配置与权限。
--
-- 配置存库，由控制台「第三方登录」页面维护；客户端密钥使用
-- MAIL_SETTINGS_KEY 加密保存（v1:<nonce>:<ciphertext>），接口只返回是否已设置。
-- 当前仅预置 Microsoft（Entra ID / 个人 Microsoft 账户）；后续接入其他
-- Provider 时扩展 CHECK 约束并插入新的种子行。

INSERT INTO permission_catalog (permission, description) VALUES
    ('oauth:settings:read',  '查看第三方登录配置'),
    ('oauth:settings:write', '修改第三方登录配置')
ON CONFLICT (permission) DO NOTHING;

INSERT INTO role_permissions (role, permission) VALUES
    ('admin', 'oauth:settings:read'),
    ('admin', 'oauth:settings:write')
ON CONFLICT (role, permission) DO NOTHING;

CREATE TABLE IF NOT EXISTS oauth_provider_settings (
    provider           TEXT PRIMARY KEY CHECK (provider IN ('microsoft')),
    enabled            BOOLEAN NOT NULL DEFAULT FALSE,
    client_id          TEXT NOT NULL DEFAULT '',
    client_secret_enc  TEXT,
    -- common / consumers / organizations / 具体租户 UUID
    tenant             TEXT NOT NULL DEFAULT 'common',
    redirect_uri       TEXT NOT NULL DEFAULT '',
    -- 逗号分隔的租户 ID 白名单；空字符串表示不额外限制
    allowed_tenants    TEXT NOT NULL DEFAULT '',
    updated_at         TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_by         UUID REFERENCES app_users(id) ON DELETE SET NULL
);

INSERT INTO oauth_provider_settings (provider) VALUES ('microsoft')
ON CONFLICT (provider) DO NOTHING;
