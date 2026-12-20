-- 0006: 社区帖子系统。
--
-- 新增：
--   * 权限：post:create / post:announce / post:moderate / post:category:manage
--   * 板块 post_categories（软停用，不做物理删除）
--   * 帖子 posts（状态 published / hidden / deleted，软删除与恢复）
--   * 评论 post_comments（扁平评论，状态与帖子一致）
--
-- 设计要点：
--   * author_id 使用 ON DELETE SET NULL：注销账户后保留帖子和评论上下文，
--     展示为「已注销用户」；私有数据（笔记、通行密钥、会话）仍随账户级联清理。
--   * 板块停用只影响新帖与迁入，不隐藏已有帖子；帖子不做物理删除。
--   * 时间戳由应用/触发器维护，updated_at 只表示作者编辑正文/标题/板块。

-- ---------------------------------------------------------------- 权限
INSERT INTO permission_catalog (permission, description) VALUES
    ('post:create',          '发布与编辑自己的帖子和评论'),
    ('post:announce',        '在公告类板块发布帖子'),
    ('post:moderate',        '管理全部帖子与评论（置顶、精华、锁定、隐藏、恢复、删除）'),
    ('post:category:manage', '管理帖子板块')
ON CONFLICT (permission) DO NOTHING;

-- 按层级继承：
--   user 拥有 post:create；moderator 继承并新增 post:announce / post:moderate；
--   admin 继承并新增 post:category:manage；super 继承全部。
INSERT INTO role_permissions (role, permission) VALUES
    ('user',      'post:create'),
    ('moderator', 'post:announce'),
    ('moderator', 'post:moderate'),
    ('admin',     'post:category:manage')
ON CONFLICT (role, permission) DO NOTHING;

-- ---------------------------------------------------------------- 板块
CREATE TABLE IF NOT EXISTS post_categories (
    id                  UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    -- 稳定标识用于链接与筛选；创建后不允许修改。
    slug                TEXT NOT NULL UNIQUE
                        CHECK (slug ~ '^[a-z0-9][a-z0-9-]{0,31}$'),
    name                TEXT NOT NULL
                        CHECK (char_length(btrim(name)) BETWEEN 1 AND 30),
    description         TEXT NOT NULL DEFAULT ''
                        CHECK (char_length(description) <= 200),
    icon                TEXT NOT NULL DEFAULT ''
                        CHECK (char_length(icon) <= 16),
    -- 在该板块发帖需要额外具备的权限；NULL 表示仅需 post:create。
    required_permission TEXT REFERENCES permission_catalog(permission)
                        ON DELETE RESTRICT,
    sort_order          INT NOT NULL DEFAULT 100,
    is_active           BOOLEAN NOT NULL DEFAULT TRUE,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at          TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS post_categories_active_order_idx
    ON post_categories (is_active, sort_order ASC, created_at ASC);

INSERT INTO post_categories
    (slug, name, description, icon, required_permission, sort_order)
VALUES
    ('announcement', '公告', '官方公告、活动与更新说明', '📢', 'post:announce', 10),
    ('guide',        '攻略', '玩法教程、建筑与红石分享', '🧭', NULL,            20),
    ('chat',         '闲聊', '日常交流与社区讨论',       '💬', NULL,            30),
    ('recruit',      '招募', '组队、服务器与活动招募',   '🤝', NULL,            40)
ON CONFLICT (slug) DO NOTHING;

-- ---------------------------------------------------------------- 帖子
CREATE TABLE IF NOT EXISTS posts (
    id               UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    category_id      UUID NOT NULL REFERENCES post_categories(id) ON DELETE RESTRICT,
    author_id        UUID REFERENCES app_users(id) ON DELETE SET NULL,
    title            TEXT NOT NULL
                     CHECK (char_length(btrim(title)) BETWEEN 1 AND 120),
    content          TEXT NOT NULL
                     CHECK (char_length(btrim(content)) BETWEEN 1 AND 50000),
    excerpt          TEXT NOT NULL DEFAULT ''
                     CHECK (char_length(excerpt) <= 200),
    status           TEXT NOT NULL DEFAULT 'published'
                     CHECK (status IN ('published', 'hidden', 'deleted')),
    pinned           BOOLEAN NOT NULL DEFAULT FALSE,
    featured         BOOLEAN NOT NULL DEFAULT FALSE,
    comments_locked  BOOLEAN NOT NULL DEFAULT FALSE,
    moderation_note  TEXT
                     CHECK (moderation_note IS NULL OR char_length(moderation_note) <= 200),
    deleted_at       TIMESTAMPTZ,
    created_at       TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at       TIMESTAMPTZ NOT NULL DEFAULT now(),
    last_activity_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    CONSTRAINT posts_deleted_at_matches_status
        CHECK ((status = 'deleted') = (deleted_at IS NOT NULL))
);

CREATE INDEX IF NOT EXISTS posts_latest_idx
    ON posts (status, pinned DESC, created_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS posts_category_latest_idx
    ON posts (category_id, status, pinned DESC, created_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS posts_activity_idx
    ON posts (status, pinned DESC, last_activity_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS posts_category_activity_idx
    ON posts (category_id, status, pinned DESC, last_activity_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS posts_author_idx
    ON posts (author_id, status, created_at DESC, id DESC);

-- ---------------------------------------------------------------- 评论
CREATE TABLE IF NOT EXISTS post_comments (
    id         UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    post_id    UUID NOT NULL REFERENCES posts(id) ON DELETE CASCADE,
    author_id  UUID REFERENCES app_users(id) ON DELETE SET NULL,
    content    TEXT NOT NULL
               CHECK (char_length(btrim(content)) BETWEEN 1 AND 2000),
    status     TEXT NOT NULL DEFAULT 'published'
               CHECK (status IN ('published', 'hidden', 'deleted')),
    deleted_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    CONSTRAINT post_comments_deleted_at_matches_status
        CHECK ((status = 'deleted') = (deleted_at IS NOT NULL))
);

CREATE INDEX IF NOT EXISTS post_comments_post_idx
    ON post_comments (post_id, status, created_at ASC, id ASC);
CREATE INDEX IF NOT EXISTS post_comments_author_idx
    ON post_comments (author_id, created_at DESC);
