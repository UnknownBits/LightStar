# 好友系统方案

本文规划 LightStar 的好友关系、请求流程、数据模型、API、前端入口与分阶段实施。设计贴合现有约定：HttpOnly Cookie 会话、RBAC 权限目录（`permission_catalog` 唯一事实源）、审计旁路、迁移只追加、邮箱属敏感字段、`/example` 仅开发模式。

## 1. 目标与边界

一期只做「双向好友 + 请求审批 + 黑名单」，不引入即时通讯、群聊或实时推送：

- 用户可通过用户 ID 或邮箱发送好友申请；对方接受后双方成为好友。
- 可查看好友列表、待处理申请、已发送申请、黑名单；可删除好友、撤销申请、拒绝申请、拉黑/解除拉黑。
- 好友关系用于后续能力（私信、帖子可见性、关注提醒），**一期不改变帖子/评论的可见性或权限**。
- 不公开好友列表；不向非好友暴露邮箱（沿用 `user:email:read` 策略）。
- 不做「单向关注」：关注/粉丝可后续以独立表 `user_follows` 补齐，避免与好友状态机耦合。

### 角色与权限

沿用现有四级角色与 allow/deny 覆盖，新增 2 个权限（`0009` 迁移写入 `permission_catalog`）：

| 权限 | 默认角色 | 说明 |
| --- | --- | --- |
| `friend:read` | `user`（super 继承） | 查看自己的好友/申请/黑名单与好友数；允许通过 ID/邮箱查可添加用户 |
| `friend:write` | `user`（super 继承） | 发送/接受/拒绝/撤销申请、删除好友、拉黑/解除拉黑 |

个人 `deny friend:write` 可实现「不接受好友申请」；`deny friend:read` 关闭好友入口。管理端不默认获得查看他人好友列表的权限，避免隐私扩散；审计日志仍由 `audit:read` 查看。

## 2. 状态机与核心规则

一对用户之间只保留**一行规范化关系**：`user_a = LEAST(requester, addressee)`、`user_b = GREATEST(requester, addressee)`，并保存 `requester_id` / `addressee_id` 记录申请方向。这样天然防止 A→B 与 B→A 双向重复申请，也简化唯一约束。

| `status` | 含义 | 允许迁移 | 触发动作 |
| --- | --- | --- | --- |
| `pending` | 待对方处理 | `accepted` / `declined` / `cancelled` / `blocked` | 发送申请；接受、拒绝、撤销、拉黑 |
| `accepted` | 好友 | `none`（删除关系行）/ `blocked` | 删除好友、拉黑（删除好友 = 物理删除该行） |
| `declined` | 已拒绝 | `pending`（重新申请）/ `blocked` | 拒绝后冷却期后才允许重新申请 |
| `blocked` | 黑名单 | `none`（解除拉黑 = 删除关系行） | 拉黑后双方禁止互发申请 |

规则细节：

1. **不能加自己**：`requester_id == addressee_id` → 400。
2. **目标必须存在且未被禁用**：不存在 → 404；`disabled` → 409（与账户状态一致，不向外部泄露过多信息可统一 404）。
3. **双向互斥**：已 `accepted` → 409「已是好友」；已 `blocked` → 403/409「无法添加该用户」；已存在 `pending` → 409「已有待处理申请」（谁发的由 `requester_id` 判定，前端展示对应文案）。
4. **拒绝冷却**：`declined` 后 24 小时内同一对关系不得再次发送申请；到期后新申请复用同一行，重置 `status='pending'`、`requester_id`、`addressee_id`、`responded_at=NULL`、`message=NULL` 与时间戳。避免「拒绝—狂发」骚扰。
5. **拉黑语义**：任一方可拉黑对方；关系行变为 `status='blocked'`、`blocked_by = actor_id`，清除旧申请消息。解除拉黑删除该行，双方回到无关系状态；拉黑同时撤销该对关系下已有的 `pending` 申请，无需额外通知表。
6. **删除好友**：`accepted` 状态下任一方可删除；物理删除规范化行，双方回到无关系状态，可重新发送申请。
7. **申请留言**：可选，≤ 120 字，纯文本（不做 Markdown），发送时按现有 `content.rs` 的清洗策略做空白/控制字符规范化；不展示在公开页面。
8. **数量上限**：每用户好友 ≤ 500、待处理收到申请 ≤ 100、已发送申请 ≤ 100、黑名单 ≤ 200，超出返回 409（防滥用与列表无限膨胀）。

### 隐私与可见性

- 好友列表、申请列表、黑名单均**仅本人可读**；接口强制以 `AuthUser.id` 为查询条件，不提供按他人 UID 查询的入口。
- `GET /api/users/{uid}` 返回的用户主页**不暴露**好友关系；后续若做「共同好友」需双方均为好友且显式授权，一期不做。
- 按邮箱发送申请时：先用 `normalize_email_shared` 规范化，再查 `app_users(email)`；**不返回「该邮箱未注册」的明确提示以外的账户细节**，且必须以 `friend:read` 为前提，避免被当作全站邮箱枚举器（配合限流）。
- 邮箱匹配只按精确小写等于，模糊搜索不开放。

## 3. 数据模型（迁移 `0009_friends.sql`）

```sql
CREATE TABLE IF NOT EXISTS friend_relationships (
    id            UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_a        UUID NOT NULL REFERENCES app_users(id) ON DELETE CASCADE,
    user_b        UUID NOT NULL REFERENCES app_users(id) ON DELETE CASCADE,
    requester_id  UUID NOT NULL REFERENCES app_users(id) ON DELETE CASCADE,
    addressee_id  UUID NOT NULL REFERENCES app_users(id) ON DELETE CASCADE,
    status        TEXT NOT NULL CHECK (status IN ('pending','accepted','declined','blocked')),
    message      TEXT CHECK (message IS NULL OR char_length(message) <= 120),
    blocked_by   UUID REFERENCES app_users(id) ON DELETE SET NULL,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    responded_at TIMESTAMPTZ,

    CONSTRAINT friend_pair_ordered CHECK (user_a < user_b),
    CONSTRAINT friend_requester_in_pair CHECK (requester_id IN (user_a, user_b)),
    CONSTRAINT friend_addressee_in_pair CHECK (addressee_id IN (user_a, user_b)),
    CONSTRAINT friend_distinct CHECK (requester_id <> addressee_id),
    CONSTRAINT friend_blocked_by_valid CHECK (
        (status = 'blocked' AND blocked_by IN (user_a, user_b))
        OR (status <> 'blocked' AND blocked_by IS NULL)
    ),
    CONSTRAINT friend_accepted_no_message CHECK (status <> 'accepted' OR message IS NULL),
    CONSTRAINT friend_unique_pair UNIQUE (user_a, user_b)
);

CREATE INDEX IF NOT EXISTS friend_req_idx
    ON friend_relationships (requester_id, status, updated_at DESC);
CREATE INDEX IF NOT EXISTS friend_add_idx
    ON friend_relationships (addressee_id, status, updated_at DESC);
CREATE INDEX IF NOT EXISTS friend_status_updated_idx
    ON friend_relationships (status, updated_at DESC);
```

设计要点：

- 规范化 `user_a < user_b` + `UNIQUE (user_a, user_b)` 在数据库层杜绝并发重复申请；并发冲突由 `From<sqlx::Error>` 映射为 409。
- `ON DELETE CASCADE`：账户注销后好友关系随账户清理，不残留指向已删除用户的幽灵关系。
- 所有写操作走单条 SQL / 事务内 `SELECT ... FOR UPDATE`（按 pair 锁定），避免「检查状态→更新」的 TOCTOU。
- `updated_at` / `responded_at` 由应用层维护（与 `posts` 一致）；时间列对外统一 UTC ISO 8601 字符串。
- 状态变更审计事件写入 `audit_logs`（`detail` 仅含关系 ID、对方 ID、动作，**不含申请留言与邮箱**）。

## 4. 后端接口

所有接口挂在 `/api` 下并受现有 `csrf_guard` 保护；除特别说明外均需要 `AuthUser` + `friend:read` / `friend:write`：

### 读取

| 方法 | 路径 | 权限 | 说明 |
| --- | --- | --- | --- |
| `GET` | `/api/friends/summary` | `friend:read` | `{ friends, incoming, outgoing, blocked }` 计数与 `capabilities: { can_read, can_write }`；供导航角标与主页卡片使用 |
| `GET` | `/api/friends` | `friend:read` | 好友列表，`{ friends: [...], next_cursor }`，游标按 `updated_at DESC, id DESC` 分页（默认 30，最大 100） |
| `GET` | `/api/friends/requests` | `friend:read` | `{ incoming: [...], outgoing: [...] }`，`status=pending`；支持 `direction=incoming\|outgoing` 与游标分页 |
| `GET` | `/api/friends/blocks` | `friend:read` | 黑名单列表，`{ blocks: [...], next_cursor }` |

列表条目统一视图（不含邮箱、不含对方的好友列表）：

```json
{
  "relationship_id": "uuid",
  "user": { "id": "uuid", "display_name": "星野" },
  "direction": "incoming",
  "status": "pending",
  "message": "一起开荒吗？",
  "created_at": "2027-01-02T12:00:00Z",
  "updated_at": "2027-01-02T12:00:00Z"
}
```

### 写入

| 方法 | 路径 | 权限 | 请求体/说明 |
| --- | --- | --- | --- |
| `POST` | `/api/friends/requests` | `friend:write` | `{ "user_id": "uuid" }` 或 `{ "email": "name@example.com" }`（二选一），可选 `message`；返回关系视图；发送后按 `content_limiter` 限流 |
| `POST` | `/api/friends/requests/{id}/accept` | `friend:write` | 仅 `addressee == me && status == pending`；返回更新后的关系视图 |
| `POST` | `/api/friends/requests/{id}/decline` | `friend:write` | 仅 `addressee == me && status == pending`；置 `declined` + `responded_at` |
| `DELETE` | `/api/friends/requests/{id}` | `friend:write` | 仅 `requester == me && status == pending`，撤销申请 |
| `DELETE` | `/api/friends/{uid}` | `friend:write` | 仅 `status == accepted`，删除好友（规范化 pair 定位） |
| `PUT` | `/api/friends/blocks/{uid}` | `friend:write` | 拉黑：无关系 / `pending` / `accepted` / `declined` 均转为 `blocked`，`blocked_by = me` |
| `DELETE` | `/api/friends/blocks/{uid}` | `friend:write` | 仅 `status == blocked && blocked_by == me`，解除拉黑；非拉黑发起方无权解除 |

约定：

- 所有 `{id}` / `{uid}` 用 `super::common::parse_uuid_field` 校验，非法值统一 400；不存在或非本人关系统一 404（不泄露他人关系是否存在）。
- 角色/权限判定复用 `AuthUser::require`；写成功后调用 `audit_best_effort` 记录 `friend_request_sent` / `friend_request_accepted` / `friend_request_declined` / `friend_request_cancelled` / `friend_removed` / `friend_blocked` / `friend_unblocked`。
- 限流：复用 `state.content_limiter`，按 `actor_id` 维度限制申请发送（例如 20 次 / 10 分钟）和按邮箱查找（例如 30 次 / 10 分钟），超限 429 + `Retry-After`。
- 新增 `repo/friends.rs` 封装全部 SQL；`api/friends.rs` 只做参数校验、权限、状态迁移与响应组装；`routes.rs` 注册路由；`api/mod.rs` 重导出；`repo/audit.rs` 增加审计事件常量。

## 5. 前端方案

- **`front/src/api.ts`**：新增 `FriendUser`、`FriendRelationship`、`FriendSummary` 类型与 `api.friends.*` 方法；`ApiError` 沿用现有错误呈现。
- **路由**：新增 `/friends`（`requiresAuth: true`，`meta.permission = 'friend:read'`），在顶部导航（登录后）与用户主页提供入口。
- **页面 `FriendsView.vue`**：使用现有 `PageHeader` / `UAlert` / `UBadge` / `UButton` / `UInput` / `UEmptyState` / `UDrawer` 等组件，分「好友 / 收到的申请 / 已发送 / 黑名单」四个 `USegmented` 视图：
  - 「添加好友」支持输入用户 UID 或邮箱 + 可选留言，提交后展示成功/冲突提示；
  - 收到的申请可接受/拒绝，已发送可撤销，好友可删除或拉黑，黑名单可解除；
  - 顶部展示 `summary` 计数（好友数、待处理角标）；
  - 所有中尺寸按钮（`UButton` 默认 medium 32px），中文文案与现有页面一致。
- **用户主页 `UserView.vue`**：查看他人时展示「发送好友申请」或当前关系状态（已发送、是好友、已拉黑），复用同一套接口与能力判断；不暴露邮箱。
- **示例页**：在 `front/src/dev/example-fixtures.ts` 增加好友mock 与 `FriendsView` 控制台场景（或 `/example` 新增面板），确保离线可测试各状态；生产构建仍不包含 `/example` 与示例代码。

## 6. 安全与 Abuse 防护

- **防骚扰**：单对关系最多一条 `pending`；拒绝后 24h 冷却；发送频率按用户与 IP 限流（复用 `content_limiter` 或 `login_limit` 思路，Redis 优先，内存降级）。
- **防枚举**：邮箱查找仅精确匹配、需登录 + `friend:read`、限流；不提供搜索建议接口；不返回用户邮箱或好友关系给第三方。
- **防越权**：所有状态迁移在服务端校验 `requester_id` / `addressee_id` / `blocked_by` 与 `AuthUser.id`；前端状态只用于按钮显隐。
- **防并发**：规范化 pair + 唯一索引 + 行锁；冲突统一 409，不产生重复行或反向申请。
- **隐私最小化**：审计不含留言和邮箱；注销级联清理；好友列表不公开。
- ** abuse 兜底**：一期不做举报入口；如上线后出现骚扰，可在 `0009` 之后追加 `friend_reports` 表并由版主按 `post:moderate` 处理。

## 7. 实施阶段

### 阶段 A：数据层与后端闭环（可独立联调）
1. 迁移 `server/migrations/0009_friends.sql`：权限、表、索引、约束。
2. `permissions.rs` 增加 `FRIEND_READ` / `FRIEND_WRITE` 常量。
3. `repo/friends.rs`：pair 规范化、列表游标查询、事务状态迁移；`repo/audit.rs` 增加事件常量。
4. `api/friends.rs` + `routes.rs` + `api/mod.rs`：接口、校验、限流、审计。
5. 单元测试（状态迁移与参数校验）+ PostgreSQL 集成测试（并发申请、拒绝冷却、双向互斥、拉黑、注销级联、隐私边界）。
6. 验证：`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test`。

### 阶段 B：前端页面与入口
1. `api.ts` 类型与接口，路由及导航入口。
2. `FriendsView.vue` 四视图与操作反馈，`UserView.vue` 关系按钮。
3. `/example` 示例/mock 与 `npm run build`（确认不产出示例 chunk）。

### 阶段 C：体验增强（按需）
1. 申请通知角标与站内消息中心（可复用后续通知系统，与帖子二期「通知」合并）。
2. 共同好友（仅在双方均非黑名单且隐私策略允许时显示）。
3. 好友分组/备注名、屏蔽某人帖子或私信（需先有私信或帖子可见性机制）。

## 8. 验收清单

- A 向 B 发申请 → B 接受 → 双方好友列表各出现对方；A 再发申请返回 409。
- B 拒绝后 24h 内 A 重发返回 409；到期后重发成功且方向重置为 A→B。
- A、B 同时互发申请只成功一条 `pending`，另一条返回 409。
- 拉黑后对方无法再发申请，接受/删除好友均被拒绝；仅拉黑方可解除。
- 删除好友后关系行消失，可重新发送申请。
- 注销账户后关系行级联删除，对方列表不再出现。
- 非本人无法读取/操作他人好友关系；邮箱查找受 `friend:read` + 限流约束；审计无留言与邮箱明文。
