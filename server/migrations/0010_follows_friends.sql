-- 0010: 关注与好友系统。
--
-- 新增：
--   * 权限 friend:manage（默认授予 user，super 继承）：使用好友功能；
--     关注功能只需登录，不新增权限。
--   * user_follows：单向关注（follower -> followee），无需审批。
--   * friend_relationships：规范化 pair 的好友关系单表，
--     status = pending / accepted / declined / blocked。
--     不变量：accepted 必须同时存在双向 user_follows（由应用层事务维护）。
--   * friend_settings：好友申请隐私设置，缺省视为 everyone。
--
-- 约定：blocked 状态下 requester_id = 拉黑方、addressee_id = 被拉黑方；
-- 好友存续期间禁止取消关注（先删除好友才能取关）。

INSERT INTO permission_catalog (permission, description) VALUES
    ('friend:manage', '查看并管理自己的好友关系、好友申请与黑名单')
ON CONFLICT (permission) DO NOTHING;

INSERT INTO role_permissions (role, permission) VALUES
    ('user', 'friend:manage')
ON CONFLICT (role, permission) DO NOTHING;

-- ---------------------------------------------------------------- 单向关注

CREATE TABLE IF NOT EXISTS user_follows (
    follower_id UUID NOT NULL REFERENCES app_users(id) ON DELETE CASCADE,
    followee_id UUID NOT NULL REFERENCES app_users(id) ON DELETE CASCADE,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),

    PRIMARY KEY (follower_id, followee_id),
    CONSTRAINT user_follows_not_self CHECK (follower_id <> followee_id)
);

CREATE INDEX IF NOT EXISTS user_follows_follower_idx
    ON user_follows (follower_id, created_at DESC, followee_id DESC);
CREATE INDEX IF NOT EXISTS user_follows_followee_idx
    ON user_follows (followee_id, created_at DESC, follower_id DESC);

-- ---------------------------------------------------------------- 好友关系

CREATE TABLE IF NOT EXISTS friend_relationships (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_a          UUID NOT NULL REFERENCES app_users(id) ON DELETE CASCADE,
    user_b          UUID NOT NULL REFERENCES app_users(id) ON DELETE CASCADE,
    requester_id    UUID NOT NULL REFERENCES app_users(id) ON DELETE CASCADE,
    addressee_id    UUID NOT NULL REFERENCES app_users(id) ON DELETE CASCADE,
    status          TEXT NOT NULL CHECK (status IN ('pending','accepted','declined','blocked')),
    request_message TEXT CHECK (request_message IS NULL OR char_length(request_message) <= 120),
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    responded_at    TIMESTAMPTZ,

    CONSTRAINT friend_pair_ordered CHECK (user_a < user_b),
    CONSTRAINT friend_requester_in_pair CHECK (requester_id IN (user_a, user_b)),
    CONSTRAINT friend_addressee_in_pair CHECK (addressee_id IN (user_a, user_b)),
    CONSTRAINT friend_distinct CHECK (requester_id <> addressee_id),
    CONSTRAINT friend_pending_unanswered CHECK (
        (status = 'pending' AND responded_at IS NULL)
        OR (status <> 'pending' AND responded_at IS NOT NULL)
    ),
    CONSTRAINT friend_message_pending_only CHECK (
        status = 'pending' OR request_message IS NULL
    ),
    CONSTRAINT friend_unique_pair UNIQUE (user_a, user_b)
);

CREATE INDEX IF NOT EXISTS friend_rel_user_a_idx
    ON friend_relationships (user_a, status, updated_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS friend_rel_user_b_idx
    ON friend_relationships (user_b, status, updated_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS friend_rel_requester_idx
    ON friend_relationships (requester_id, status, updated_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS friend_rel_addressee_idx
    ON friend_relationships (addressee_id, status, updated_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS friend_rel_blocked_idx
    ON friend_relationships (requester_id, updated_at DESC, id DESC)
    WHERE status = 'blocked';

-- ---------------------------------------------------------------- 好友隐私设置

CREATE TABLE IF NOT EXISTS friend_settings (
    user_id        UUID PRIMARY KEY REFERENCES app_users(id) ON DELETE CASCADE,
    request_policy TEXT NOT NULL DEFAULT 'everyone'
                   CHECK (request_policy IN ('everyone','nobody')),
    updated_at     TIMESTAMPTZ NOT NULL DEFAULT now()
);
