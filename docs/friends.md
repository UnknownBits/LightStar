# 关注与好友系统方案

本文规划 LightStar 的**单向关注**、**双向好友**与**动态追踪**。按产品规则：单向关注即可追踪对方动态；互相关注后可进一步申请好友；直接申请好友并被同意时默认补足互相关注。设计沿用现有约定：HttpOnly Cookie 会话、RBAC 权限目录、迁移只追加、邮箱属敏感字段、写请求统一经过 `csrf_guard`、`/example` 仅开发模式。

> 状态：已完成实现（迁移 `0010_follows_friends.sql`、后端 `repo/follows.rs` / `repo/friends.rs` / `api/follows.rs` / `api/friends.rs` 与前端 `FriendsView` / `UserRelationshipBar` / 关注动态流 / `/example` mock）。

> 迁移编号：`docs/microsoft-oauth.md` 已预留 `0009_oauth_identities.sql`，本方案使用 **`0010_follows_friends.sql`**；如实施顺序变化，以届时下一个可用编号为准。

## 1. 目标、边界与关键取舍

### 关系分层

| 关系 | 方向 | 产生方式 | 作用 |
| --- | --- | --- | --- |
| 关注 | 单向（`follower → followee`） | 直接关注，无需审批 | 在「关注」动态流中追踪对方发布的帖子；显示关注 / 粉丝数与列表 |
| 互相关注 | 双向 | 双方各自关注 | 可进一步发起好友申请；主页显示「互相关注」 |
| 好友 | 双向 + 申请审批 | 互关后任一方向发起申请并同意；或直接申请并被同意（自动互关） | 更强的社交关系，为后续私信、分组等能力预留 |

核心规则：

1. **单向关注**无需对方同意，立即生效；可随时取消关注。
2. **互相关注**本身不要求审批，是两条关注记录同时存在。
3. **好友申请**：互相关注后任一方可发起；也允许**直接**向任意可添加用户发起好友申请（不要求先关注）。
4. **接受好友申请**：接受成功即成为好友，并在同一事务内补齐双向关注（`A→B` 与 `B→A` 均存在），即「直接申请好友并同意，默认互关」。
5. **好友关系始终以互相关注为前提**：成为好友后**不能直接取消关注**（服务端返回 409「已是好友，请先删除好友」），必须先删除好友关系，再自行取消关注；「删除好友」只删除好友关系、保留当前互关状态，此时可重新申请好友，也可再取消自己的关注（对方的关注保留）。
6. **拉黑**：解除好友关系、删除双方关注，并禁止后续关注 / 好友申请；解除拉黑后不自动恢复关系与关注。
7. **动态追踪一期范围**：`GET /api/posts?feed=following` 仅聚合「我关注的人」发布的已发布帖子（复用现有帖子列表排序、板块筛选与游标分页）；评论 / 点赞等统一事件流放到后续阶段，不新建 `user_activities` 表。
8. **不做**（一期）：私聊 / 群聊、实时推送、邮箱查找或邮箱邀请、按昵称搜索、内容级拉黑（拉黑一期只影响关注与好友互动，不隐藏帖子 / 评论）、公开好友列表。

### 关键取舍

- **关注无需审批，好友才需要审批**：单向关注用于内容订阅，低摩擦、可随时取关；好友代表更强关系，需要对方同意，因此单独维护申请状态机。
- **好友不依赖「先互关」才能申请**：产品要求直接申请好友并同意时默认互关。若强制必须先互关再申请会与这一规则冲突；因此好友申请对关注状态无前置条件，接受时统一补齐互关。
- **好友存续期间禁止取消关注**：避免一次取关隐式破坏好友关系，保证「好友 ⇒ 互相关注」不变量，同时让「解除好友」与「取关」两个动作各自明确；删除好友保留互关，之后再取关只移除自己的关注。
- **不引入按邮箱 / 昵称的用户搜索**：继续以帖子作者主页、主页操作按钮、复制 `/user/{uid}` 链接和关注列表作为发现入口，避免邮箱枚举与公开通讯录。
- **不设黑名单 / 好友数 / 收到申请硬上限**：黑名单是安全能力，不能被配额卡住；仅做发送侧限额（待处理发出好友申请 ≤ 50）与频率限流。
- **普通关注 / 好友操作不写安全审计日志**：避免污染安全审计与让 `audit:read` 看到社交关系；后续如做举报 / 版主治理，再单独记录治理动作审计。

## 2. 权限与隐私

### RBAC 与入口权限

| 权限 | 默认角色 | 说明 |
| --- | --- | --- |
| `friend:manage` | `user`（`super` 继承） | 使用好友相关操作：好友申请、接受 / 拒绝 / 撤销、删除好友、黑名单、好友设置 |

- **关注功能不新增权限**：任意已登录且账户未禁用的用户都可以关注 / 取关（登录态 `AuthUser` 即可），遵循「允许单向关注追踪动态」。
- 好友相关接口与页面（`/friends`）需要 `friend:manage`；`deny friend:manage` 可停用某账户的好友功能，但不影响其关注他人或查看关注动态（如需更严格处置可禁用账户）。
- 禁止向不具备 `friend:manage` 的被禁用 / 不可用目标发送好友申请；目标不可用统一返回 403 `friend_request_unavailable`，不泄露具体原因（禁用 / 无权限 / 隐私 / 被拉黑）。
- 前端 `meta.permission` 与服务端权限判断分离：前端只隐藏入口，服务端始终校验。

### 隐私与可见性

- **关注关系**：对已登录用户公开——用户主页返回 `followers_count` / `following_count`，并提供关注 / 粉丝列表；游客仍无法访问用户主页（沿用现有 `AuthUser` 要求）。
- **好友关系**：仅本人可读；不提供查看他人好友列表的接口；`UserView` 只展示当前用户与目标用户之间的好友状态。
- **好友申请隐私**：`friend_settings.request_policy`（`everyone` 默认 / `nobody`）只控制**新的好友申请**，不影响关注、关注动态与已有待处理申请的接受。缺省无记录视为 `everyone`。
- **被拉黑隐藏**：被对方拉黑的一方查询关系状态时，关注状态显示未关注、好友状态显示 `none`；尝试关注 / 申请好友均返回统一的不可用错误，不暴露被拉黑事实。
- **输出字段最小化**：所有社交接口的用户摘要只包含 `{ id, display_name }`，绝不含 `email` / `role` / `permissions` / `status` / `password_hash` / `passkey_count`。好友列表与关注列表均不返回邮箱。
- **输入**：好友申请附言可选，规范化空白 / 控制字符后 ≤ 120 字符（Unicode 字符数），纯文本渲染；仅 `pending` 期间保存，进入终态清空。

### 限流

复用 `state.content_limiter`（Redis 优先、内存降级、fail-open）：

- 关注 / 取关：按 `actor_id` 限流（例如 10 分钟 60 次），防止批量脚本关注；超限 429 + `Retry-After`。
- 发送好友申请：按 `actor_id` 限流（例如 10 分钟 20 次）；待处理发出申请 ≤ 50（事务内检查，发送方维度），防止堆积骚扰；收到方、好友总数、黑名单不设硬上限。
- 失败统一使用 `ApiError::too_many_requests_after`，文案不暴露「已被拒绝 / 被拉黑」。

## 3. 关系状态机与核心规则

### 关注状态

| 状态 | 组成 | UI / 操作 |
| --- | --- | --- |
| 无关系 | 无关注行 | 显示「关注」或「回关」（若对方关注我） |
| 单向关注 | A→B | A 可取消关注；B 可「回关」成为互关 |
| 互相关注 | A→B 且 B→A | 双方显示「互相关注」；任一方可发起好友申请 |
| 好友 | 互关 + `friend_relationships.status = accepted` | 显示「好友」及删除 / 拉黑操作 |

关注写操作规则：

- 关注自己 → 400；目标不存在 → 404；目标已禁用或任一方向存在 `blocked` → 403 `follow_unavailable`。
- `POST /api/user/follows/{uid}` 幂等：已关注返回 200；在事务内 `INSERT ... ON CONFLICT DO NOTHING`。
- `DELETE /api/user/follows/{uid}`：在 pair 事务锁内检查双方关系；若当前是 `accepted` 好友，返回 409（「已是好友，请先删除好友」）且不修改任何数据；否则删除 `me → uid` 的关注记录，本就没有关注时幂等返回 `{ ok: true }`。
- 拉黑同一事务内删除双向关注记录（`DELETE FROM user_follows WHERE (follower_id = A AND followee_id = B) OR ...`），解除拉黑不恢复关注。

### 好友关系状态

一对用户只有**一行**规范化好友关系：`user_a = LEAST(u1, u2)`、`user_b = GREATEST(u1, u2)`，用 `requester_id` / `addressee_id` 记录方向。继续采用单表（`friend_relationships`）而不是多表，原因：唯一约束天然防止同一对用户同时存在好友 / 待处理 / 拉黑；不保留申请历史，隐私留存少且无需清理任务；写操作只锁一行。关注关系独立存 `user_follows`，两者组合得到完整社交状态。

| `status` | 含义 | 允许动作 | 结果 / 联动 |
| --- | --- | --- | --- |
| `pending` | 待对方处理（不要求互关） | 接受（addressee） | → `accepted`；同一事务内补齐双向关注（`ON CONFLICT DO NOTHING`）；清空附言 |
| | | 拒绝（addressee） | → `declined`，`responded_at = now`，清空附言 |
| | | 撤销（requester） | 删除关系行 |
| | | 任一方拉黑 | → `blocked`，拉黑方记为 `requester_id`，删除双向关注，清空附言 |
| | | 对方 pending 时反向申请 | 自动接受 → `accepted`（同样补齐互关） |
| `accepted` | 好友 | 任一方删除好友 | 删除关系行；**保留双方当前关注关系** |
| | | 任一方取消关注 | 拒绝：409「已是好友，请先删除好友」，关系与关注均不变 |
| | | 任一方拉黑 | → `blocked`，删除双向关注 |
| `declined` | 已拒绝（冷却记录） | 冷却 24h 后原申请人重发 | 复用该行 → `pending`，方向重置，`responded_at = NULL`，写入新附言 |
| | | 任一方拉黑 | → `blocked`，删除双向关注 |
| `blocked` | 黑名单 | 拉黑方解除 | 删除关系行；不恢复关注 / 好友 |
| | | 被拉黑方关注 / 申请 / 解除 | 统一拒绝，不泄露拉黑状态 |

规则细节：

1. **不能加自己**：400；目标不存在 404；目标 `disabled` / 无 `friend:manage` / `request_policy = nobody` / 任一方向 `blocked` → 统一 403 `friend_request_unavailable`。
2. **直接申请不要求互关**：任何可添加用户都能收到/发出好友申请；互相关注只是常见的申请时机。接受时一定补齐双向关注，满足「直接申请好友并同意，默认互关」。
3. **幂等与自动接受**：
   - 已是 `accepted`：重复发送返回 200（已是好友）；
   - 同方向 `pending`：重复发送返回 200 现有待处理关系（不重复插入、不重置附言）；
   - 反方向 `pending`：自动接受并补齐互关，返回 `accepted`；
   - 冷却期内重发：429 + `Retry-After`（不暴露被拒绝）；冷却期外复用 `declined` 行重置为 `pending`。
4. **拉黑不可被被拉黑方覆盖**：A 已拉黑 B 时，B 再调用拉黑 A 保持拉黑方为 A，接口幂等成功；仅拉黑方本人可解除。被拉黑方的 `follows/status` 返回未关注，`friends/status` 返回 `none`。
   - **禁用账户**：被禁用的账户**可以被正常用户拉黑**（拉黑目标不要求 `active`，不存在才返回 404；禁用不会自动清理既有关系，其他用户仍可删除好友 / 取消关注 / 拉黑）；但禁用账户在 `AuthUser` 认证层即被拒绝（会话吊销），**无法登录，也无法拉黑别人或执行任何关注 / 好友操作**。禁用账户作为被拉黑方时同样看不到拉黑事实。
5. **并发**：所有涉及关注 / 好友 pair 的写操作（关注、取关、申请、接受、拒绝、撤销、拉黑、解除）在事务内先获取 pair 级 advisory lock（如 `pg_advisory_xact_lock(hashtextextended(pair_key, 0))`，`pair_key = user_a || ':' || user_b`），再读状态并写入；`user_follows` 主键与好友表 `UNIQUE (user_a, user_b)` 作为最终兜底。并发互发好友申请最终收敛为 `accepted`；取消关注与接受好友并发时只有先拿到锁的一方生效——若好友已先成立，取关返回 409，若取关先完成，随后接受会补齐互关，不会留下「好友但未互关」或「accepted 但缺少关注」的脏数据（集成测试覆盖）。
6. **不变量校验**：`friend_relationships.status = 'accepted'` 必须同时存在两条 `user_follows` 记录；由上述事务与锁维护，不额外加跨表触发器（保持应用层逻辑清晰，测试覆盖）。
7. **拒绝冷却 24 小时**：用 `declined.responded_at` 计算剩余时间，由服务端生成 `Retry-After`；客户端不传时间。
8. **账户注销**：`ON DELETE CASCADE` 清理关注、好友关系与好友设置；不保留「已注销好友」。

## 4. 数据模型（迁移 `0010_follows_friends.sql`）

```sql
INSERT INTO permission_catalog (permission, description) VALUES
    ('friend:manage', '查看并管理自己的好友关系、好友申请与黑名单')
ON CONFLICT (permission) DO NOTHING;

INSERT INTO role_permissions (role, permission) VALUES
    ('user', 'friend:manage')
ON CONFLICT (role, permission) DO NOTHING;

-- 单向关注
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

-- 好友关系（单表规范化 pair）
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

-- 好友隐私设置；无记录 = everyone
CREATE TABLE IF NOT EXISTS friend_settings (
    user_id        UUID PRIMARY KEY REFERENCES app_users(id) ON DELETE CASCADE,
    request_policy TEXT NOT NULL DEFAULT 'everyone'
                   CHECK (request_policy IN ('everyone','nobody')),
    updated_at     TIMESTAMPTZ NOT NULL DEFAULT now()
);
```

说明：

- `blocked` 状态约定 `requester_id = 拉黑方`、`addressee_id = 被拉黑方`，无需额外 `blocked_by` 列。
- `request_message` 只允许在 `pending` 存在；接受、拒绝、拉黑时清空。
- 关注行删除由业务事务维护（取关、拉黑、注销）；好友关系接受时补写双向关注。
- 排序统一使用 `(时间 DESC, id DESC)` 游标；时间由应用层维护并输出 UTC ISO 8601 字符串，与现有 repo 风格一致。

## 5. 后端接口

所有接口位于 `/api` 下，受全局 `csrf_guard` 保护；除特别说明外需要登录态 `AuthUser`。

### 关注与动态

| 方法 | 路径 | 说明 |
| --- | --- | --- |
| `POST` | `/api/user/follows/{uid}` | 关注 `{uid}`；幂等；自己 400；目标不存在 404；禁用 / 被拉黑 403 `follow_unavailable`；限流 429 |
| `DELETE` | `/api/user/follows/{uid}` | 取消关注；若当前是 `accepted` 好友，返回 409（「已是好友，请先删除好友」）且不改动数据；否则幂等删除 `me → uid` 关注，返回 `{ ok: true }` |
| `GET` | `/api/user/follows/status/{uid}` | `{ following, followed_by, mutual }`；被对方拉黑时三者均为 `false`；自己可返回全 `false` |
| `GET` | `/api/users/{uid}/followers?limit=&cursor=` | 目标用户的粉丝列表，`{ users: [{ id, display_name }], next_cursor }`；默认 30、最大 100 |
| `GET` | `/api/users/{uid}/following?limit=&cursor=` | 目标用户的关注列表，同上 |
| `GET` | `/api/users/{uid}` | 在现有公开资料上新增 `followers_count` / `following_count`；仍不含邮箱等敏感字段 |
| `GET` | `/api/posts?feed=following&...` | 现有帖子列表扩展 `feed` 参数：`following` 只返回「我关注的人」的已发布帖子，复用 `sort` / `category` / `limit` / `cursor`；未登录返回 401；与 `author` 参数互斥（同时传 400） |

- 关注关系对已登录用户公开；列表/资料接口仍需 `AuthUser`，不返回邮箱或其他敏感字段。
- 帖子接口的 `feed=following` 实现在现有 `posts` 列表 SQL 中增加 `author_id IN (SELECT followee_id FROM user_follows WHERE follower_id = $me)` 分支，保持现有排序与游标分页语义；隐藏 / 删除帖子继续不可见。
- 关注操作不需要 `friend:manage`；频率限制按 `actor_id` 执行。

### 好友

所有好友接口需要 `friend:manage`（前端路由 meta 同步）；`{id}` / `{uid}` 用 `parse_uuid_field` 校验，非法 400；非本人关系或不存在统一 404。

读取：

| 方法 | 路径 | 返回 |
| --- | --- | --- |
| `GET` | `/api/friends/summary` | `{ friends, incoming, outgoing, blocks, request_policy }`；导航角标 / 页面头部 |
| `GET` | `/api/friends?limit=&cursor=` | `{ friends: [{ relationship_id, user, since }], next_cursor }`，`since = responded_at` |
| `GET` | `/api/friends/requests?direction=incoming\|outgoing&limit=&cursor=` | `{ requests: [{ relationship_id, user, message, created_at }], next_cursor }`，仅 `pending`；默认 `incoming` |
| `GET` | `/api/friends/blocks?limit=&cursor=` | `{ blocks: [{ user, blocked_at }], next_cursor }` |
| `GET` | `/api/friends/status/{uid}` | `{ status, relationship_id }`；`status`: `self` / `none` / `outgoing_pending` / `incoming_pending` / `friends` / `blocked_by_me`；被对方拉黑映射为 `none` |
| `GET` | `/api/friends/settings` | `{ request_policy }` |

写入：

| 方法 | 路径 | 请求体 / 行为 |
| --- | --- | --- |
| `POST` | `/api/friends/requests` | `{ "user_id": "uuid", "message"?: "..." }`；幂等 / 自动接受 / 直接申请规则见 §3；返回 `{ status: "pending" \| "accepted", relationship }`；失败 400/403/404/429 |
| `POST` | `/api/friends/requests/{id}/accept` | 仅 `addressee == me && status == pending`（已接受幂等 200）；事务内补齐双向关注并置 `accepted`；返回好友视图 |
| `POST` | `/api/friends/requests/{id}/decline` | 仅 `addressee == me && status == pending`；置 `declined`、`responded_at = now`、清空附言；返回 `{ ok: true }` |
| `DELETE` | `/api/friends/requests/{id}` | 仅 `requester == me && status == pending`，删除关系行；返回 `{ ok: true }` |
| `DELETE` | `/api/friends/{uid}` | 仅 `status == accepted`，删除好友关系行（保留双方关注）；返回 `{ ok: true }` |
| `PUT` | `/api/friends/blocks/{uid}` | 拉黑：自己 400，目标不存在 404，**目标为 `disabled` 允许拉黑**；无关系则插入 `blocked`，已有关系转 `blocked`；同一事务删除双向关注；若已被对方拉黑则保持原拉黑方不变；幂等返回 `{ ok: true }` |
| `DELETE` | `/api/friends/blocks/{uid}` | 仅 `status == blocked && requester_id == me` 才删除关系行；其他 404；返回 `{ ok: true }` |
| `PATCH` | `/api/friends/settings` | `{ "request_policy": "everyone" \| "nobody" }`；UPSERT `friend_settings`；返回 `{ request_policy }` |

列表 `user` 统一只含 `{ id, display_name }`；好友列表条目含 `since`，申请条目含可选 `message` 与 `created_at`。

### 实现落点

- 迁移：`server/migrations/0010_follows_friends.sql`。
- 新文件：`server/src/repo/follows.rs`、`server/src/api/follows.rs`、`server/src/repo/friends.rs`、`server/src/api/friends.rs`。
- 修改：`permissions.rs`（`FRIEND_MANAGE`）、`api/mod.rs`、`routes.rs`、`repo/users.rs`（主页统计）、`repo/posts.rs` / `api/posts.rs`（`feed=following` 分支，或新增专用查询函数）；**不修改** `repo/audit.rs`，普通社交操作不写安全审计。
- 所有 pair 写事务复用 `repo/friends.rs` 内的 pair 锁 helper；`follows` 写操作也共用同一 pair 锁，确保取关 / 接受 / 拉黑并发安全。

## 6. 前端方案

- **`front/src/api.ts`**：新增 `FollowStatus`、`FollowerUser`、`FriendshipStatus`、`FriendSummary`、`FriendListItem`、`FriendRequestItem`、`FriendBlockItem` 等类型与 `api.follows.*`、`api.friends.*`、`api.userFollowers/userFollowing` 方法；`listPosts` 增加 `feed?: 'all' | 'following'`。
- **路由与导航**：
  - `/friends`（`requiresAuth` + `meta.permission = 'friend:manage'`），标题「好友与关注」；登录且具备权限时顶部导航显示「好友」和待处理申请角标。
  - 轻量 Pinia `stores/friends.ts` 缓存 `summary`，布局挂载登录后加载、好友操作后刷新；MVP 不轮询。
  - 关注入口对所有登录用户可见，不依赖 `friend:manage`。
- **`UserView.vue`**：
  - 展示 `followers_count` / `following_count`（点击打开 `UDrawer` 展示关注 / 粉丝列表，支持在列表内关注 / 取关）。
  - 关系操作区（登录且非自己）：
    - 关注按钮：未关注显示「关注」；对方关注我时显示「回关」；已关注（非互关）显示「已关注 / 取消关注」；互相关注显示「互相关注」，点击可取消关注；**已是好友时取消关注不可用**（按钮禁用或点击提示「已是好友，请先删除好友后再取消关注」），需先通过好友操作删除好友，之后才可取消关注。
    - 好友按钮（具备 `friend:manage` 时显示）：`none` → 「加好友」（互相关注时可文案提示「互相关注，添加好友」）；`incoming_pending` → 接受 / 拒绝；`outgoing_pending` → 已发送 / 撤回；`friends` → 已是好友 / 删除好友；`blocked_by_me` → 已拉黑 / 解除拉黑。
    - 接受好友申请时若当前尚未互关，确认弹窗提示「同意后将自动互相关注」；接口失败统一展示通用提示，不推断拉黑原因。
    - 保留「复制主页链接」按钮，便于分享 `/user/{uid}`。
  - 关系状态并行请求 `GET /api/user/follows/status/{uid}` 与 `GET /api/friends/status/{uid}`（无好友权限时跳过后者）；操作后用返回值局部更新。
- **`PostsView.vue`**：新增「全部 / 关注」动态切换（`USegmented`）：已登录可选「关注」，调用 `api.listPosts({ feed: 'following', ... })`，保留排序、板块筛选、分页与空态（未关注或关注的人暂未发帖）；未登录隐藏该选项或引导登录。首页 `HomeView.vue` 可后续增加关注动态摘要。
- **`FriendsView.vue`**：`PageHeader` + 视图切换：
  - 好友、收到的申请、已发送、黑名单、我的关注（关注列表支持取关；好友行标注「好友」且禁用取关并提示先删除好友；删除好友后保留互关，可在「我的关注」中再取关）；
  - 顶部「添加好友」弹窗（`UModal`）：输入 UID 或粘贴主页链接（前端解析 `/user/<uuid>`，支持纯 UUID），可选 120 字附言与字数统计；不提供邮箱 / 昵称搜索；
  - 设置区：`USwitch`「允许他人向我发送好友申请」调用 `PATCH /api/friends/settings`；
  - 使用中尺寸 `UButton`（默认 32px）、`UEmptyState` / `ULoading` / `UAlert`，中文文案一致。
- **`/example`**：在 `front/src/dev/example-fixtures.ts` 补充 `/api/user/follows/*`、`/api/friends/*` mock 与关系按钮 / 关注动态示例；`/example` 及示例代码生产构建不包含。
- 现有 `UShareInvite` 仍为开发示例页纯前端演示，不接入本方案。

## 7. 安全、隐私与验证

- **权限与越权**：好友接口逐次校验 `friend:manage`；关注接口校验登录；每个写操作校验操作者在关系中的角色（follower / requester / addressee / blocker）；不提供读取他人好友列表接口。
- **不变量**：好友 `accepted` ⇒ 双向 `user_follows` 同时存在；所有 pair 写操作在 advisory lock 事务内完成；关注 / 取关 / 接受 / 拉黑 / 解除的并发测试覆盖。
- **防滥用**：关注与好友请求分别限流；同对仅一条好友关系行；拒绝 24h 冷却；待处理发出申请 ≤ 50；黑名单无上限；被拉黑方失败与不可用目标统一文案。
- **隐私**：社交接口不返回邮箱等敏感字段；关注列表登录可见、好友列表仅本人；不写安全审计；申请附言仅 pending 留存、终态清空；注销级联清理所有关注 / 好友 / 设置。
- **动态安全**：`feed=following` 只返回已发布帖子，不能通过参数读取隐藏 / 删除帖子；`author` 与 `feed=following` 互斥。
- **测试（`friend_tests.rs` / `follow_tests.rs`，真实 PostgreSQL + Router，参照 `post_tests.rs`）**：
  - 关注 / 取关幂等；自己 / 不存在 / 禁用 / 被拉黑；`follows/status` 各方向；关注 / 粉丝列表分页与计数；
  - `GET /api/posts?feed=following` 仅含已关注作者的已发布帖子，未登录 401，隐藏 / 删除帖子不出现，与 `author` 互斥；
  - 单向申请 → 接受 → 双方互关且成为好友；拒绝 / 撤销 / 幂等 / 24h 冷却与 `Retry-After`；
  - 直接申请（零关注或单向关注）被同意后自动补齐双向关注；互相关注后申请流程一致；
  - 反向 pending 自动接受 + 补齐互关；双向并发发送收敛为 `accepted`；
  - 好友状态下取消关注 → 409「已是好友，请先删除好友」，好友与双向关注均保持不变；删除好友 → 保留互关；删除后再取消关注 → 成功且仅删除自己的关注、对方关注保留；
  - 拉黑（无关系 / pending / accepted / declined 四种来源）删除双向关注与好友关系；被拉黑方 status 隐藏；再次拉黑不覆盖原拉黑方；仅拉黑方可解除；解除后不恢复关注 / 好友；
  - 禁用账户可被正常用户拉黑并解除；禁用账户调用拉黑 / 取关 / 好友接口被 `AuthUser` 拒绝（403），不会产生任何关系变更；
  - 目标无 `friend:manage` / `disabled` / `request_policy = nobody` 拒绝申请；修改隐私设置生效；
  - 注销账户级联清理关注 / 好友 / 设置；接口与审计无邮箱 / 附言泄露。
- **单元测试**：pair 规范化顺序、pair 锁 key 一致性、状态迁移规则、游标编解码、附言长度校验。
- **前端**：`npm run build`（`vue-tsc` + `vite build`）通过且生产产物无 `/example`；浏览器实测 `/example` mock、`UserView`、`PostsView` 关注流与 `/friends` 各状态。

## 8. 分阶段实施

### 阶段 A：数据库与后端
1. `server/migrations/0010_follows_friends.sql`：权限、`user_follows`、`friend_relationships`、`friend_settings` 与索引。
2. `repo/follows.rs` + `api/follows.rs`：关注 / 取关 / 状态 / 关注与粉丝列表；扩展用户主页计数。
3. `repo/posts.rs` / `api/posts.rs`：帖子列表支持 `feed=following`。
4. `repo/friends.rs` + `api/friends.rs`：好友申请 / 接受（补互关）/ 拒绝 / 撤销 / 删除 / 拉黑 / 设置 / summary / 列表 / status；`permissions.rs`、`api/mod.rs`、`routes.rs` 接线。
5. 单元测试 + PostgreSQL 集成测试；`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test`。

### 阶段 B：前端
1. `api.ts` 类型与方法、`stores/friends.ts`、`/friends` 路由与导航入口/角标。
2. `UserView.vue` 关注与好友操作区、关注/粉丝抽屉、接受自动互关提示；`PostsView.vue` 关注动态切换。
3. `FriendsView.vue` 五个视图、添加好友弹窗、隐私开关、确认弹窗。
4. `/example` mock/示例、`npm run build`、浏览器实测。

### 阶段 C：后续增强（按需）
1. 通知中心 / 邮件提醒好友申请与关注动态（与帖子二期通知合并）。
2. 统一动态流（帖子 + 评论 + 自定义事件 `user_activities`）、首页关注摘要。
3. 举报与版主治理（`friend_reports`，仅治理动作写审计）；内容级拉黑 / 关键词过滤。
4. 公共用户名 `handle` / 用户搜索、关注隐私设置、好友分组 / 备注、私信。
