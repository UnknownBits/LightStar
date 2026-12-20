# 帖子系统（一期）

一期实现「板块 + 帖子 + 扁平评论 + 版主管理」：**游客可读**，所有写操作需要登录。点赞、收藏、举报、图片上传、楼中楼、搜索、草稿/定时发布、热榜、通知留到二期。

## 权限与角色

在现有 RBAC 上新增四个权限（迁移 `0006_posts.sql`）：

| 权限 | 默认授予 | 说明 |
| --- | --- | --- |
| `post:create` | `user` | 发帖、编辑自己的帖子、发表评论；所有登录角色继承 |
| `post:announce` | `moderator` | 在公告类板块发帖 |
| `post:moderate` | `moderator` | 管理全部帖子与评论 |
| `post:category:manage` | `admin` | 管理帖子板块 |

有效权限仍由「角色继承 ∪ 个人 allow − 个人 deny」实时计算：

- 对用户个人 `deny post:create` 可达到**禁言**效果：不能发帖、编辑或评论，但仍可删除自己的帖子/评论。
- 想授予普通用户公告板块发帖权限，可个人 `allow post:announce`。
- 前端权限判断只用于显隐入口，真正判定全部在服务端。

## 板块

表 `post_categories`：

- `slug`：小写字母、数字、连字符，以字母或数字开头，最长 32；**创建后不可修改**，重复返回 409。
- `name` 1–30 字，`description` ≤ 200 字，`icon` ≤ 16 字，`sort_order` 越小越靠前。
- `required_permission`：在该板块发帖除 `post:create` 外还需具备的权限，必须存在于 `permission_catalog`；`NULL` 表示无额外要求。
- `is_active`：停用后从公开板块列表消失，不能新发帖或把帖子迁入；**已有帖子仍可公开阅读**。板块不做物理删除。

种子板块：`announcement`（公告，`required_permission = post:announce`）、`guide`（攻略）、`chat`（闲聊）、`recruit`（招募）。

公开接口 `GET /api/post-categories` 只返回启用板块，并按当前请求者计算 `can_post`（游客恒为 `false`）。

## 帖子状态与可见性

| 状态 | 公开可见 | 作者可见 | 版主可见 | 说明 |
| --- | --- | --- | --- | --- |
| `published` | 是 | 是 | 是 | 唯一公开状态 |
| `hidden` | 否 | 是 | 是 | 作者不可编辑或评论，仍可删除 |
| `deleted` | 否 | 否 | 是 | 软删除，版主可恢复 |

对无权查看者一律返回 **404**（不泄露隐藏/已删除内容是否存在）。

详情接口返回 `capabilities`，按当前请求者计算：`can_edit`（作者本人、状态为 `published` 且具备 `post:create`）、`can_delete`、`can_moderate`、`can_comment`。游客四个字段恒为 `false`。

版主接口 `POST /api/posts/{id}/moderate` 支持：

- `pin` / `unpin`、`feature` / `unfeature`；
- `lock` / `unlock`：只对 `published` 状态生效，隐藏/删除状态返回 409；
- `hide`：`published` → `hidden`，可带 `note`（≤ 200 字）写入 `moderation_note`；
- `restore`：`hidden` / `deleted` → `published`，清空 `deleted_at` 与 `moderation_note`；已是 `published` 返回 409；
- 操作未引起状态变化时幂等成功（返回 `{ "ok": true }`）且**不写审计**；对 `deleted` 帖子做除 `restore` 外的操作返回 409。

## 评论

表 `post_comments` 为扁平评论（无楼中楼）：

- 列表 `GET /api/posts/{id}/comments` 返回 `{ "comments": [...] }`，每项含 `author`、`status`、`deleted_at`、`can_delete`、`can_moderate`。版主可见全部状态，普通用户与游客只看到 `published`。
- 发表要求登录、`post:create`，且帖子处于 `published` 并解锁评论，否则 409；限流超出 429。
- 评论按**纯文本**保存与展示（规范化换行、去除首尾空白），不渲染 Markdown，前端不使用 `v-html` 渲染评论。
- 作者删除自己的已发布评论不写审计；版主删除评论写入 `post_comment_moderated`（`action = delete`）。
- 版主接口 `POST /api/posts/{id}/comments/{cid}/moderate` 支持 `hide` / `restore`：重复隐藏幂等且不写审计；对已发布评论 `restore` 返回 409；对已删除评论 `hide` 返回 409。
- 普通用户删除不存在、他人或不可见评论一律返回 404，不泄露存在性。

## 接口一览

| 方法与路径 | 认证 / 权限 | 说明 |
| --- | --- | --- |
| `GET /api/post-categories` | 公开（可选会话） | 启用板块与 `can_post` |
| `GET /api/admin/post-categories` | `post:category:manage` | 含停用板块 |
| `POST /api/admin/post-categories` | `post:category:manage` | 创建板块 |
| `PATCH /api/admin/post-categories/{id}` | `post:category:manage` | 修改板块（slug 不可改） |
| `GET /api/posts` | 公开（可选会话） | 已发布帖子列表，排序/筛选/游标分页 |
| `GET /api/posts/mine` | 登录 | 自己的 `published` + `hidden` 帖子 |
| `GET /api/admin/posts` | `post:moderate` | 管理端列表，可按状态筛选 |
| `POST /api/posts` | `post:create` + 板块额外权限 | 发帖；请求体上限 512 KiB |
| `GET /api/posts/{id}` | 公开（可选会话） | 详情；无权限查看返回 404 |
| `PATCH /api/posts/{id}` | `post:create` + 作者 + `published` | 编辑标题/正文/板块；上限 512 KiB |
| `DELETE /api/posts/{id}` | 作者本人（`published`/`hidden`）或 `post:moderate` | 软删除；版主可删任意未删除帖子 |
| `POST /api/posts/{id}/moderate` | `post:moderate` | 版主操作帖子 |
| `GET /api/posts/{id}/comments` | 公开（可选会话） | 评论列表；帖子不可见时 404 |
| `POST /api/posts/{id}/comments` | `post:create` | 发表评论；上限 512 KiB |
| `DELETE /api/posts/{id}/comments/{cid}` | 作者删除自己的已发布评论，或 `post:moderate` | 软删除评论 |
| `POST /api/posts/{id}/comments/{cid}/moderate` | `post:moderate` | 隐藏 / 恢复评论 |

错误统一为 `{ "error": { "code", "message" } }`：参数错误 400、未登录 401、无权限 403、不可见/不存在 404、状态冲突 409、请求体过大 413、限流 429（带 `Retry-After`）。

## 列表与游标分页

- `sort=latest`（默认）：`pinned DESC, created_at DESC, id DESC`。
- `sort=active`：同样置顶优先，其后按 `last_activity_at DESC, id DESC`；发表评论会刷新 `last_activity_at`。
- `limit` 默认 20，超过 50 按 50 处理；`limit` 必须是大于 0 的整数。
- 游标编码：base64url（无填充）`pinned(0|1)|YYYY-MM-DDTHH:MM:SS.ffffffZ|uuid`，内部按微秒精度比较，避免同秒多帖漏行；非法游标 400。
- 支持 `category=<slug>` 与 `author=<用户 UUID>` 筛选；非法 UUID 返回 400。
- 列表项不返回正文 `content`，只返回纯文本摘要 `excerpt`。

## 输入限制与内容安全

- 标题：去首尾空白后 1–120 个 Unicode 字符；正文 1–50,000 字符；评论 1–2,000 字符；拒绝 NUL；`\r\n` / `\r` 统一为 `\n`。
- 帖子与评论写路由使用 `DefaultBodyLimit::max(512 * 1024)`，超限返回 413。
- 数据库保存 Markdown 源文 `content`；`excerpt` 写入时生成约 160 字纯文本。
- 详情接口实时生成 `content_html`：`pulldown-cmark` 解析后由 `ammonia` 清洗。
  - 原始 HTML 被禁用，标签源码按文本转义显示。
  - 链接只允许 `http` / `https` / `mailto`，统一添加 `rel="noopener noreferrer nofollow"`。
  - 图片只允许 `http` / `https`，统一添加 `loading="lazy"` 与 `referrerpolicy="no-referrer"`。
  - 相对 URL、`javascript:`、`data:` 等全部拒绝。
- 前端不引入 Markdown 库，只显示服务端返回的 `content_html`；评论使用文本插值。

## 限流

写操作按用户固定窗口计数（`ContentLimiter`，配置 `REDIS_URL` 时用 Redis，否则进程内存；Redis 故障时 fail-open 仅记录日志）：

- 发帖：10 分钟内最多 5 篇；
- 评论：1 分钟内最多 10 条；
- 超限返回 429 + `Retry-After`（秒），参数校验先于计数，非法请求不消耗配额。

## 账户注销与匿名保留

`posts.author_id` 与 `post_comments.author_id` 使用 `ON DELETE SET NULL`，与私有数据（笔记、通行密钥、会话）的级联清理区分：

- 账户注销后帖子和评论保留，展示为「已注销用户」（`author.id = null`）；
- 版主仍可管理这些无主内容；`can_edit` / `can_delete` 对普通用户为 `false`。

## 审计

复用 `audit_logs`（无外键，清理测试数据时按 `actor_id` / `target_id` 手动删除）：

| 事件 | 触发 |
| --- | --- |
| `post_moderated` | 版主置顶/精华/锁定/隐藏/恢复等有效状态变化 |
| `post_deleted` | 作者或版主删除帖子（`detail.by` 为 `author` / `moderator`） |
| `post_comment_moderated` | 版主隐藏/恢复/删除评论 |
| `post_category_managed` | 创建或修改板块 |

审计仍是旁路能力：写入失败只记日志，不回滚已成功的业务操作。幂等（无状态变化）的操作不写审计。

## 数据表

- `post_categories`：板块（软停用、不删除）。
- `posts`：帖子；`status IN ('published','hidden','deleted')`，CHECK 约束保证 `deleted` 与 `deleted_at` 一致；含 `pinned` / `featured` / `comments_locked` / `moderation_note` / `last_activity_at`。
- `post_comments`：评论；`status` 同帖子，软删除。
- `post_likes` 等互动表仅二期预留，未创建。

## 前端

- 路由：`/posts`（帖子广场）、`/posts/mine`（我的帖子）、`/posts/new`（发帖）、`/posts/:id`（详情与评论）、`/posts/:id/edit`（编辑）。`/posts/new` 与编辑页需要登录且具备 `post:create`。
- 组件：`components/posts/PostCard.vue`、`MarkdownContent.vue`；页面 `PostsView.vue`、`PostDetailView.vue`、`PostEditorView.vue`、`MyPostsView.vue`。
- 首页展示最新帖子（游客可见）；顶部导航增加「帖子」入口；用户主页增加「我的帖子 / TA 的帖子」入口（`/posts?author=<uid>`）。
- 控制台侧栏按权限过滤，新增：
  - `PostModerationPanel.vue`（`post:moderate`）：按状态/板块/作者筛选，执行版主操作；
  - `PostCategoryPanel.vue`（`post:category:manage`）：创建/编辑/启停板块。
- `auth.canManage` 纳入 `post:moderate` 与 `post:category:manage`，只有帖子管理权限的角色也能进入控制台。

## 测试

后端集成测试在 `server/src/post_tests.rs`，使用真实 PostgreSQL 与 Axum Router（`tower::ServiceExt::oneshot`），未设置 `LIGHTSTAR_TEST_DATABASE_URL` 时自动跳过：

```powershell
# 从 server/.env 读取连接串后运行（不要把真实连接串打印到终端）
cargo test
```

覆盖游客公开读取与 404 隔离、权限继承与 deny 禁言、公告板块限制、状态迁移冲突、评论锁定与审核、审计事件与幂等、账户注销匿名保留、限流 429 + `Retry-After`、游标分页/排序/筛选、板块管理、输入校验与请求体大小限制。

## 二期计划

点赞/收藏/举报、图片上传、楼中楼、搜索、草稿/定时发布、热榜、通知。
