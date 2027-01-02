# 好友系统方案

本文规划 LightStar 的好友关系、请求审批、黑名单与前端入口。方案按现有架构约束设计：HttpOnly Cookie 会话、RBAC 权限目录、迁移只追加、邮箱属敏感字段、写请求统一经过 `csrf_guard`、`/example` 仅开发模式。

> 迁移编号：`docs/microsoft-oauth.md` 已预留 `0009_oauth_identities.sql`，本方案使用 **`0010_friends.sql`**；如实施顺序发生变化，以当时下一个可用编号为准。

## 1. 目标、边界与关键取舍

一期目标：登录用户之间建立**双向好友**关系（发送申请 → 接受 / 拒绝 / 撤销），管理好友与黑名单，并在用户主页提供关系操作入口。

明确不做（一期）：

- 不做单聊、群聊、实时推送；不做单向「关注 / 粉丝」（后续如有需要单独建 `user_follows`，避免与好友状态机耦合）。
- **一期只提供 UID / 主页链接添加，不提供按邮箱查找或邮箱邀请**。邮箱没有 `user:email:read` 时属于敏感字段，开放邮箱反查会给所有登录用户一个「邮箱是否注册」的探测面，而社区里通过帖子作者进入用户主页、分享主页链接已足够完成好友发现；如以后确实需要，应做成带确认令牌的「邮箱邀请」流程，而不是直接查找账户。
- **好友 / 拉黑一期不影响帖子、评论的可见性与互动**；UI 文案明确写「加入黑名单仅阻止好友互动」，内容级屏蔽与举报放到后续阶段。
- **不限制黑名单数量**，也不设好友数、收到申请数的硬上限：黑名单是安全功能，不应因配额失效；收到申请由发送方限流保护。仅保留发送侧限额（待处理发出申请 ≤ 50）和频率限制。
- **不公开好友列表、不新增查看他人好友的接口**；好友关系属于私人社交数据。
- **普通好友操作不写安全审计日志**。申请人 / 好友关系不属于安全事件，全部写入 `audit_logs` 会污染安全审计并让 `audit:read` 角色看到社交关系；申请留言等隐私数据也不落审计。保留业务表中的时间戳即可；后续若增加举报 / 版主治理，再单独记录治理动作审计（`friend_report_moderated`）。

### 与初版方案相比的关键修正

1. 删除邮箱查找路径，避免邮箱枚举侧信道，简化接口。
2. 用独立的 `friend_settings.request_policy` 表达「是否接受好友申请」，不再把 `deny friend:write` 当隐私开关。
3. 权限合并为单个 `friend:manage`，避免 `read` / `write` 拆分产生无意义的状态组合。
4. 补充 `GET /api/friends/status/{uid}` 与 `GET/PATCH /api/friends/settings`：前者是 `UserView` 渲染按钮所必需，后者承载隐私开关。
5. 互为反向的 pending 申请改为**自动接受**（双方都已主动添加），并明确同向重复申请幂等；取消申请 = 删除关系行，不再保留 `cancelled` 幽灵状态。
6. 取消黑名单 / 好友 / 收到申请硬上限，只保留发送侧限额与频率限流。
7. 移除普通好友操作的审计写入；规范化表去掉多余的 `blocked_by` 列（`blocked` 状态下用 `requester_id` 表示拉黑方）。

## 2. 权限与隐私

### RBAC

在 `permission_catalog` 新增一个权限（默认授予 `user`，`super` 按层级继承；`moderator` / `admin` 不额外继承社交权限）：

| 权限 | 默认角色 | 说明 |
| --- | --- | --- |
| `friend:manage` | `user` | 查看并管理自己的好友、申请、黑名单与好友设置；向具备该权限的其他用户发送申请 |

- 前端 `meta.permission = 'friend:manage'` 只用于隐藏入口，服务端每次请求仍调用 `AuthUser::require(permissions::FRIEND_MANAGE)`。
- `deny friend:manage` 可让管理员停用某账户的好友功能；**是否接受好友申请由隐私设置控制**，两者互不替代。
- 向目标发送申请时检查目标存在、非 `disabled`、具备 `friend:manage`、未拉黑双方且 `request_policy != 'nobody'`；任一不满足统一返回 403 `friend_request_unavailable`（「暂时无法向该用户发送好友申请」），不区分具体原因，避免探测黑名单或隐私设置。

### 隐私设置

新增 `friend_settings` 表（每个用户最多一行，缺省视为 `everyone`）：

- `request_policy`: `'everyone'`（默认）| `'nobody'`。后续若增加「好友的好友可见」只需扩展 CHECK 与新逻辑。
- 用独立表而不是给 `app_users` 加列：好友域数据自包含，不修改账户核心表与 `USER_COLUMNS`。

### 输入与限流

- `message`：可选申请附言，去除首尾空白、折叠控制字符后 ≤ 120 字符（按 Unicode 字符计数），纯文本渲染（Vue 自动转义），不做 Markdown。
- 频率限制复用 `state.content_limiter`（Redis 优先、内存降级、fail-open）：按 `actor_id` 限制发送申请（例如 10 分钟 20 次）；超限返回 429 + `Retry-After`。
- 发送侧待处理上限 50 条（事务内计数），防止长期向大量用户堆积申请；收到方、黑名单、好友总数不设硬上限。

## 3. 状态机与核心规则

一对用户只有**一行**规范化关系：`user_a = LEAST(u1, u2)`、`user_b = GREATEST(u1, u2)`，用 `requester_id` / `addressee_id` 记录申请人方向。采用单表而非「好友表 + 申请表 + 拉黑表」三表：

- 单表唯一约束天然保证同一对用户不会同时存在好友、待处理申请或拉黑；
- 不需要为被拒绝 / 已撤销的申请保留历史（减少隐私留存，也无需清理任务）；
- 查询与状态迁移只锁一行，事务简单；三表模型适合需要申请历史与多轮审批的产品，当前场景收益不足。

### 状态定义

| `status` | 含义 | 允许动作 | 结果 |
| --- | --- | --- | --- |
| `pending` | 待对方处理 | 接受（addressee） | → `accepted`，`responded_at = now`，清空附言 |
| | | 拒绝（addressee） | → `declined`，`responded_at = now`，清空附言 |
| | | 撤销 / 删除（requester） | 删除关系行 |
| | | 任一方拉黑 | → `blocked`，`requester_id = 拉黑方`，清空附言 |
| | | 对方正在 pending 时反向申请 | 自动接受 → `accepted` |
| `accepted` | 好友 | 任一方删除好友 | 删除关系行 |
| | | 任一方拉黑 | → `blocked`，`requester_id = 拉黑方` |
| `declined` | 已拒绝（冷却记录） | 冷却（24h）结束后原申请人重发 | 复用该行 → `pending`，方向重置、`responded_at = NULL`、写入新附言 |
| | | 任一方拉黑 | → `blocked` |
| `blocked` | 黑名单 | 拉黑方解除 | 删除关系行 |
| | | 被拉黑方尝试加好友 / 解除 / 接受 | 被拒绝，不泄露拉黑状态 |

规则细节：

1. **不能加自己**：400。
2. **目标不可用**：目标不存在 → 404；`disabled` / 无 `friend:manage` / `request_policy=nobody` / 任一方向已被拉黑 → 统一 403 `friend_request_unavailable`。
3. **幂等与自动接受**：
   - 已是 `accepted`：重复发送返回 200（已是好友，不重复插入）；
   - 同方向 `pending`：重复发送返回 200 现有待处理关系（不重复插入、不重置留言）；
   - 反方向 `pending`（对方已申请我，我又点添加）：自动接受并返回 `accepted`；
   - 冷却期内重复申请：429 + `Retry-After`（剩余秒数），提示文案不暴露「已被拒绝」；
   - 冷却期外：复用 `declined` 行重新置为 `pending`。
4. **拉黑优先且不可被覆盖**：若 A 已拉黑 B，B 再调用「拉黑 A」不改变拉黑方（仍为 A），接口幂等成功但不影响 A 的黑名单；只有拉黑方本人可解除。被拉黑方读取 `/status/{uid}` 时返回 `none`（不暴露被拉黑事实），发送申请返回上面的统一 403。
5. **并发**：所有 pair 写操作在同一事务中先获取 pair 级 advisory lock（如 `pg_advisory_xact_lock(hashtextextended(pair_key, 0))`，`pair_key = user_a || ':' || user_b`），再读取状态并迁移；`UNIQUE (user_a, user_b)` 作为最终兜底。这样并发互发一定收敛为 `accepted`，接受与拉黑竞态也不会产生半状态。
6. **拒绝冷却 24 小时**：用 `declined.responded_at` 判断；由服务端统一计算，客户端不传时间。
7. **账户注销**：`ON DELETE CASCADE` 清理关系与设置；不保留「已注销好友」。

## 4. 数据模型（迁移 `0010_friends.sql`）

```sql
INSERT INTO permission_catalog (permission, description) VALUES
    ('friend:manage', '查看并管理自己的好友关系、好友申请与黑名单')
ON CONFLICT (permission) DO NOTHING;

INSERT INTO role_permissions (role, permission) VALUES
    ('user', 'friend:manage')
ON CONFLICT (role, permission) DO NOTHING;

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

CREATE TABLE IF NOT EXISTS friend_settings (
    user_id        UUID PRIMARY KEY REFERENCES app_users(id) ON DELETE CASCADE,
    request_policy TEXT NOT NULL DEFAULT 'everyone'
                   CHECK (request_policy IN ('everyone','nobody')),
    updated_at     TIMESTAMPTZ NOT NULL DEFAULT now()
);
```

说明：

- `blocked` 状态约定 `requester_id = 拉黑方`、`addressee_id = 被拉黑方`，因此不需要额外 `blocked_by` 列，也避免外键 `ON DELETE SET NULL` 与 CHECK 约束冲突。
- `request_message` 只允许在 `pending` 存在；接受、拒绝、拉黑时清空，降低隐私数据留存。
- 排序统一使用 `updated_at DESC, id DESC`；时间列由应用层维护并统一输出 UTC ISO 8601 字符串（读取时用 `to_char(... AT TIME ZONE 'UTC', ...)`，与现有 repo 一致）。
- `DELETE /requests/{id}`（撤销）和删除好友、解除拉黑都是物理删除关系行；没有 `cancelled` 状态。

## 5. 后端接口

所有接口位于 `/api/friends*`，需要登录态 `AuthUser` 且通过 `friend:manage` 权限检查；写请求受全局 `csrf_guard` 保护。返回结构：

### 读取

| 方法 | 路径 | 说明 |
| --- | --- | --- |
| `GET` | `/api/friends/summary` | `{ friends, incoming, outgoing, blocks, request_policy }`；导航角标与页面头部使用 |
| `GET` | `/api/friends?limit=&cursor=` | 好友列表 `{ friends: [{ relationship_id, user, since }], next_cursor }`，`since = responded_at`；默认 30、最大 100 |
| `GET` | `/api/friends/requests?direction=incoming\|outgoing&limit=&cursor=` | 待处理申请列表 `{ requests: [{ relationship_id, user, message, created_at }], next_cursor }`，默认 `incoming` |
| `GET` | `/api/friends/blocks?limit=&cursor=` | 黑名单 `{ blocks: [{ user, blocked_at }], next_cursor }` |
| `GET` | `/api/friends/status/{uid}` | 当前用户与目标用户的关系：`{ status, relationship_id }`；status 取值 `self` / `none` / `outgoing_pending` / `incoming_pending` / `friends` / `blocked_by_me`；被对方拉黑映射为 `none` |
| `GET` | `/api/friends/settings` | `{ request_policy }` |

统一约束：

- `user` 视图只包含 `{ id, display_name }`，**绝不含 email / role / permissions / status / passkey 等字段**。
- `{uid}` / `{id}` 用 `parse_uuid_field` 校验（非法 400）；他人关系中不存在的 id 统一 404。
- `next_cursor` 为上一页最后一条的 `id`（配合 `(updated_at, id)` 复合游标时编码为不透明字符串；建议直接返回 `"<updated_at>|<id>"` 并在服务端校验，与审计日志纯 `id` 游标区分）。若希望实现更简单，也可只按 `id DESC` 排序并接受非时间顺序；好友场景更推荐 `(updated_at, id)` 游标。

### 写入

| 方法 | 路径 | 请求体 / 行为 |
| --- | --- | --- |
| `POST` | `/api/friends/requests` | `{ "user_id": "uuid", "message"?: "..." }`。幂等 / 自动接受规则见 §3；返回 `{ status: "pending" \| "accepted", relationship: {...} }`；失败 400/403/404/429 |
| `POST` | `/api/friends/requests/{id}/accept` | 仅 `addressee == me && status == pending`（已接受幂等返回 200）；返回好友视图；其他状态/身份 404 或 409 |
| `POST` | `/api/friends/requests/{id}/decline` | 仅 `addressee == me && status == pending`；置 `declined`、`responded_at = now`、清空附言；返回 `{ ok: true }` |
| `DELETE` | `/api/friends/requests/{id}` | 仅 `requester == me && status == pending`，删除关系行；返回 `{ ok: true }` |
| `DELETE` | `/api/friends/{uid}` | 仅 `status == accepted` 且对方为当前好友，删除关系行；返回 `{ ok: true }` |
| `PUT` | `/api/friends/blocks/{uid}` | 拉黑：无关系则插入 `blocked` 行；已有关系则转 `blocked`；若已被对方拉黑则保持原拉黑方不变。幂等，返回 `{ ok: true }` |
| `DELETE` | `/api/friends/blocks/{uid}` | 仅 `status == blocked && requester_id == me` 才删除关系行；其他返回 404，返回 `{ ok: true }` |
| `PATCH` | `/api/friends/settings` | `{ "request_policy": "everyone" \| "nobody" }`；UPSERT `friend_settings`；返回 `{ request_policy }` |

实现落点：

- 新文件：`server/migrations/0010_friends.sql`、`server/src/repo/friends.rs`、`server/src/api/friends.rs`。
- 修改：`permissions.rs`（`FRIEND_MANAGE`）、`api/mod.rs`（重导出）、`routes.rs`（注册路由）；**不修改** `repo/audit.rs`。
- HTTP 层只做参数校验、权限、状态码与响应视图；所有 SQL 与 pair 锁在 `repo/friends.rs`；目标用户权限 / 状态检查复用 `repo::user_by_id` / `repo::authorization_snapshot` + `permissions::effective_permissions`。
- 状态迁移错误使用明确错误文案：目标不可用统一 `friend_request_unavailable`；冷却和频率限制返回 429 + `Retry-After`，文案统一「暂时无法发送好友申请，请稍后再试」。

## 6. 前端方案

- **`front/src/api.ts`**：新增 `FriendUser`、`FriendSummary`、`FriendListItem`、`FriendRequestItem`、`FriendBlockItem`、`FriendshipStatus` 类型及 `api.friends.*` 方法；沿用现有 `ApiError` 提示。
- **路由与导航**：新增 `/friends`（`requiresAuth` + `meta.permission = 'friend:manage'`）；登录且具备权限时在顶部导航显示「好友」和待处理申请数角标。新增轻量 Pinia `stores/friends.ts` 缓存 summary，在布局挂载登录后加载、好友操作后刷新；MVP 不轮询，后续通知中心统一处理实时更新。
- **`FriendsView.vue`**：`PageHeader` + 四个 `USegmented` 视图：
  - 好友：好友列表（`UAvatar` + 昵称 + 成为好友时间）、删除好友、拉黑、加载更多；
  - 收到的申请：展示附言与时间，接受 / 拒绝；
  - 已发送：展示附言与时间，撤回申请；
  - 黑名单：解除拉黑（需 `UModal` 二次确认）；
  - 顶部「添加好友」弹窗（`UModal`）：输入用户 UID 或粘贴主页链接（前端解析 `/user/<uuid>`，也支持纯 UUID），可选 120 字附言和字数计数；不提供邮箱输入框；
  - 设置区：`USwitch` 控制「允许他人向我发送好友申请」，保存调用 `PATCH /api/friends/settings`。
  - 所有操作使用中尺寸 `UButton`（默认 32px），中文文案；列表与空态复用 `UEmptyState` / `ULoading` / `UAlert`。
- **`UserView.vue`**：
  - 查看他人主页时调用 `/api/friends/status/{uid}`（登录且具备权限），按 `status` 渲染操作区：`none` → 添加好友（弹窗填写附言）；`outgoing_pending` → 已发送 / 撤回；`incoming_pending` → 接受 / 拒绝；`friends` → 互为好友 / 删除；`blocked_by_me` → 已拉黑 / 解除拉黑；`self` 不显示。
  - 操作完成后用接口返回值更新本地状态；失败用 `UAlert` 或页面内提示（不暴露被拉黑原因）。
  - 增加「复制主页链接」按钮，便于分享 `/user/{uid}` 作为好友发现入口。
- **`/example`**：在 `front/src/dev/example-fixtures.ts` 增加 `/api/friends/*` mock 与 `FriendsView` 示例场景（含空态、错误态、各关系按钮），生产构建不得包含示例代码。
- 现有 `UShareInvite` 仍是开发示例页的纯前端演示组件，不接入本方案；以后做「邀请好友」时再基于真实好友接口扩展。

## 7. 安全、隐私与验证

- **越权**：每个写接口校验操作者身份（requester / addressee / blocker）与当前状态；不提供读取他人好友列表的接口；`status` 对被拉黑方隐藏拉黑事实。
- **防枚举**：不提供按邮箱 / 昵称搜索；发送请求对不可用目标统一 403 文案；UUID 不存在返回 404（无法枚举有效 UUID）。
- **防滥用**：同对仅一条关系行；自动接受互发；拒绝后 24h 冷却；发送频率限流 + 待处理发出上限 50；黑名单不设上限。
- **并发**：pair 级 advisory lock 事务 + `UNIQUE (user_a, user_b)`；互发、双重点击、接受与拉黑并发都不产生半状态。
- **隐私留存**：留言仅 pending 期间保存；终态清空；审计不记录社交关系；注销级联清理。
- **测试（`friend_tests.rs`，真实 PostgreSQL + Router，参照 `post_tests.rs`）**：
  - 单向申请 → 接受 / 拒绝 / 撤销；重复同向申请幂等；已好友重复申请幂等；
  - 反向 pending 自动接受；双向并发发送最终为 `accepted`；
  - 拒绝后 24h 内重发 429 + `Retry-After`；把 `responded_at` 回拨 24h 后可重发并复用同一行；
  - 拉黑（无关系 / pending / accepted / declined 四种来源）；被拉黑方 status 为 `none`、申请统一 403；已被对方拉黑时再次 PUT 不改变拉黑方；仅拉黑方可解除；解除后可重新申请；
  - 目标 disabled / 无 `friend:manage` / `request_policy=nobody` 均拒绝；修改隐私设置生效；
  - 删除好友 / 撤销 / 注销账户后的级联清理；分页与游标；
  - 响应与审计中不出现邮箱或留言泄露（审计表无新增社交事件）。
- **单元测试**：pair 规范化顺序、状态迁移辅助函数、游标编解码、留言字符长度校验。
- **前端**：`npm run build`（`vue-tsc` + `vite build`）通过，生产产物无 `/example`；浏览器实测接口 mock 下的 `/friends` 与 `UserView` 各状态。

## 8. 分阶段实施

### 阶段 A：数据库与后端
1. `server/migrations/0010_friends.sql`：权限、`friend_relationships`、`friend_settings`、索引。
2. `permissions.rs` 增加 `FRIEND_MANAGE`；`repo/friends.rs` 实现 pair 事务、列表、状态查询与设置；`api/friends.rs` 实现全部接口、限流与错误映射；注册路由并导出。
3. 单元测试 + PostgreSQL 集成测试；`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test`。

### 阶段 B：前端
1. `api.ts` 类型与接口、`stores/friends.ts`、路由与导航入口。
2. `FriendsView.vue`、`UserView.vue` 关系操作区、添加好友弹窗与确认弹窗。
3. `/example` mock 与示例、`npm run build`、浏览器实测。

### 阶段 C：后续增强（按需）
1. 通知中心 / 邮件提醒好友申请（可与帖子二期的通知系统合并）。
2. 举报与版主治理（`friend_reports`，仅治理操作写审计）。
3. 把拉黑扩展到帖子 / 评论过滤或私信；公共用户名 `handle` / 搜索（需先设计隐私可见性）。
4. 好友备注 / 分组、共同好友。
