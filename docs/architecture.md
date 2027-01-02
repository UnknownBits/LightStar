# 架构说明

本文描述当前代码的分层与模块边界，便于后续扩展。认证细节见 [`auth-bff.md`](./auth-bff.md)，WebAuthn 算法与安全审计见 [`webauthn.md`](./webauthn.md)，帖子系统见 [`posts.md`](./posts.md)。

## 技术栈

- 后端：Rust + Axum + sqlx（PostgreSQL），Redis 存会话、WebAuthn 挑战与限流计数
- 前端：Vue 3 + Vite + Pinia + Vue Router，TypeScript
- 认证：HttpOnly Cookie 会话；密码 + 邮箱验证码 + WebAuthn 通行密钥；第三方登录（Microsoft OAuth）仅提供控制台配置管理，登录流程待实现
- 授权：四级角色（user / moderator / admin / super）+ 权限目录 + 个人 allow/deny
- 社区：板块 + 帖子 + 扁平评论，游客可读；Markdown 服务端渲染与清洗
- 社交：单向关注与关注动态流；好友需申请审批（接受时自动互关）；黑名单与好友申请隐私设置

## 后端目录

```text
server/src/
├── main.rs          启动装配：日志、迁移、Redis、监听、优雅退出
├── config.rs        环境变量 → Config
├── bootstrap.rs     super 首次引导、reset-password 子命令
├── routes.rs        路由表、CORS、CSRF 来源校验、静态文件
├── api/             HTTP 处理器（按业务分文件）
│   ├── account.rs   注册 / 登录 / 会话 / 资料 / 注销
│   ├── audit.rs     审计日志只读查询（事件/用户筛选、游标分页）
│   ├── email.rs     验证码、邮件设置、测试邮件
│   ├── follows.rs   单向关注、关系状态、关注/粉丝列表
│   ├── friends.rs   好友申请 / 好友 / 黑名单 / 隐私设置
│   ├── oauth.rs     第三方登录（Microsoft OAuth）配置管理
│   ├── passkeys.rs  通行密钥注册与登录
│   ├── permissions.rs 角色与权限管理
│   ├── notes.rs     笔记
│   ├── post_categories.rs 帖子板块（公开 + 管理端）
│   ├── posts.rs     帖子列表 / 详情 / 发布 / 编辑 / 删除 / 版主操作
│   ├── post_comments.rs 评论列表 / 发表 / 删除 / 版主操作
│   ├── misc.rs      健康检查、用户列表 / 公开资料
│   └── common.rs    会话、用户视图、邮箱规范化等共享逻辑
├── repo/            数据访问层，调用方统一使用 `repo::xxx`
│   ├── users.rs         账户读写
│   ├── authorization.rs 授权快照、角色/覆盖、super 引导
│   ├── mail.rs          邮件配置与验证码
│   ├── follows.rs       关注与粉丝列表
│   ├── friends.rs       好友关系 pair 事务、黑名单与隐私设置
│   ├── oauth.rs         第三方登录配置读写
│   ├── passkeys.rs      通行密钥
│   ├── notes.rs         笔记
│   ├── post_categories.rs 板块查询与更新（slug 不可改）
│   ├── posts.rs         帖子读写、游标分页、状态变更
│   ├── post_comments.rs 评论读写与活动时间刷新
│   └── audit.rs         审计事件、写入与只读查询
├── auth.rs          会话提取（AuthUser / OptionalAuthUser）、密码哈希、Cookie
├── content.rs       文本规范化、摘要、Markdown 安全渲染
├── content_limit.rs 内容写入限流（内存 / Redis，fail-open）
├── passkey.rs       WebAuthn 注册 / 断言校验（ES256/RS256/EdDSA，attestation=none）
├── mailer/          SMTP 与邮件服务商 API
├── secret.rs        控制台敏感设置加解密（邮件密钥 / OAuth 客户端密钥，XChaCha20Poly1305）
├── session/         会话存储（内存 / Redis）
├── flow.rs          WebAuthn 挑战存储（内存 / Redis）
├── login_limit.rs   登录失败限流（密码 / 通行密钥，内存 / Redis，账户 + IP 双维度）
├── permissions.rs   权限常量、角色层级、有效权限计算
├── models.rs        数据库行类型与对外 DTO
├── post_tests.rs    帖子系统真实 PostgreSQL + Router 集成测试
├── friend_tests.rs  关注与好友系统真实 PostgreSQL + Router 集成测试
└── error.rs         统一错误响应
```

约定：

- HTTP 层不直接写 SQL，所有查询集中在 `repo/`。
- `permission_catalog` 是权限名的唯一事实源；`permissions.rs` 只保留代码里需要引用的常量。
- 邮箱属于敏感字段：只有具备 `user:email:read` 的请求才会在用户列表中返回。
- 审计写入是旁路能力，失败只记日志，不回滚已成功的业务操作。
- 迁移只追加，不修改已应用的 `server/migrations/*.sql`。

## 前端目录

```text
front/src/
├── api.ts            fetch 封装、API 类型、错误类型
├── router/           路由与 requiresAuth / requiresManager / permission 守卫
├── stores/auth.ts    登录态、角色、权限、canManage、bootstrap
├── stores/friends.ts 好友摘要缓存（导航角标 / 好友页 / 操作后刷新）
├── views/            页面级组件（首页、帖子、用户主页、好友与关注、登录、账户、控制台等）
├── components/       前端组件
│   ├── ui/           通用 UI（Card、UAlert、UBadge、UButton、UChart、UEmptyState、UField、ULink、ULoading、USegmented、PageHeader）
│   ├── layout/       顶部导航与搜索（Bar、MenuItem、SearchBox）
│   ├── posts/        帖子卡片、Markdown 内容展示
│   ├── friends/      用户主页关系操作条（关注 / 回关 / 好友申请 / 删除 / 拉黑与关注列表抽屉）
│   └── console/      控制台概览 Dashboard（统计卡片、折线/环形图、目标进度、近期用户与动态）与独立面板（用户列表、邮件设置、第三方登录、帖子管理、帖子板块、审计日志）
├── assets/patterns.css 跨页面复用的布局模式（列表、表格、工具栏、搜索框、加载更多等）
└── utils/            账户状态文案、审计事件文案、帖子状态文案、ECharts 按需注册、WebAuthn 辅助、BEM 工具、UI 色调类型
```

前端权限判断只用于隐藏入口（UX），真正的授权判定始终在服务端。

## 请求生命周期

```text
浏览器
  → Vite dev server（/api 代理）或 Caddy（生产 TLS）
  → Axum Router
      → TraceLayer
      → CORS
      → csrf_guard（写请求校验 Origin）
      → handler
          → AuthUser：读取会话 → authorization_snapshot → 计算有效权限
          → repo::* → PostgreSQL / Redis
```

授权快照在每次请求时现算，不缓存；改角色或权限后下一次请求立即生效。

## 数据表

| 表 | 用途 |
| --- | --- |
| `app_users` | 账户、密码哈希、状态、邮箱验证时间 |
| `user_roles` | 用户 → 角色（单角色） |
| `roles` | 角色及层级 rank |
| `role_permissions` | 角色默认授权 |
| `permission_catalog` | 权限目录与描述 |
| `user_permission_overrides` | 个人 allow / deny 覆盖 |
| `user_passkeys` | WebAuthn 凭证 |
| `user_notes` | 笔记 |
| `email_verifications` | 邮箱验证码哈希与限流记录 |
| `mail_settings` | 邮件通道单例配置（密钥加密） |
| `oauth_provider_settings` | 第三方登录配置（当前仅 `microsoft`；客户端密钥加密，接口只返回是否已设置） |
| `audit_logs` | 安全审计事件；账户状态变化由 `0005` 触发器写入，覆盖直接 SQL 修改 |
| `post_categories` | 帖子板块（软停用，slug 不可改，可按权限限制发帖） |
| `posts` | 帖子（Markdown 源文、状态 published/hidden/deleted、置顶/精华/评论锁） |
| `post_comments` | 扁平评论（纯文本，状态与软删除） |
| `user_follows` | 单向关注关系（follower → followee） |
| `friend_relationships` | 好友关系规范化 pair（pending / accepted / declined / blocked，黑名单与申请共用） |
| `friend_settings` | 好友申请隐私设置（everyone / nobody） |
| `_sqlx_migrations` | 迁移版本 |

会话、WebAuthn 挑战与登录失败计数不在 PostgreSQL：配置 `REDIS_URL` 时存 Redis，否则存进程内存。审计触发器写入异常只发 WARNING，不阻断状态变更。
