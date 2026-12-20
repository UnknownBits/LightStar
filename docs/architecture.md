# 架构说明

本文描述当前代码的分层与模块边界，便于后续扩展。认证细节见 [`auth-bff.md`](./auth-bff.md)。

## 技术栈

- 后端：Rust + Axum + sqlx（PostgreSQL），Redis 存会话与 WebAuthn 挑战
- 前端：Vue 3 + Vite + Pinia + Vue Router，TypeScript
- 认证：HttpOnly Cookie 会话；密码 + 邮箱验证码 + WebAuthn 通行密钥
- 授权：四级角色（user / moderator / admin / super）+ 权限目录 + 个人 allow/deny

## 后端目录

```text
server/src/
├── main.rs          启动装配：日志、迁移、Redis、监听、优雅退出
├── config.rs        环境变量 → Config
├── bootstrap.rs     super 首次引导、reset-password 子命令
├── routes.rs        路由表、CORS、CSRF 来源校验、静态文件
├── api/             HTTP 处理器（按业务分文件）
│   ├── account.rs   注册 / 登录 / 会话 / 资料 / 注销
│   ├── email.rs     验证码、邮件设置、测试邮件
│   ├── passkeys.rs  通行密钥注册与登录
│   ├── permissions.rs 角色与权限管理
│   ├── notes.rs     笔记
│   ├── misc.rs      健康检查、用户列表 / 公开资料
│   └── common.rs    会话、用户视图、邮箱规范化等共享逻辑
├── repo/            数据访问层，调用方统一使用 `repo::xxx`
│   ├── users.rs         账户读写
│   ├── authorization.rs 授权快照、角色/覆盖、super 引导
│   ├── mail.rs          邮件配置与验证码
│   ├── passkeys.rs      通行密钥
│   ├── notes.rs         笔记
│   └── audit.rs         审计事件与写入
├── auth.rs          会话提取（AuthUser）、密码哈希、Cookie
├── passkey.rs       WebAuthn 注册 / 断言校验
├── mailer/          SMTP 与邮件服务商 API，密钥加解密
├── session/         会话存储（内存 / Redis）
├── flow.rs          WebAuthn 挑战存储（内存 / Redis）
├── login_limit.rs   密码登录失败限流（内存 / Redis，账户 + IP 双维度）
├── permissions.rs   权限常量、角色层级、有效权限计算
├── models.rs        数据库行类型与对外 DTO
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
├── router/           路由与 requiresAuth / requiresManager 守卫
├── stores/auth.ts    登录态、角色、权限、bootstrap
├── views/            页面级组件（首页、登录、账户、控制台等）
├── components/       通用组件（Card、Bar、UButton、ULink…）
│   └── console/      控制台内的独立面板（当前：邮件设置）
└── utils/            账户状态文案、WebAuthn 辅助、BEM 工具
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
| `audit_logs` | 安全审计事件；账户状态变化由 `0005` 触发器写入，覆盖直接 SQL 修改 |
| `_sqlx_migrations` | 迁移版本 |

会话、WebAuthn 挑战与登录失败计数不在 PostgreSQL：配置 `REDIS_URL` 时存 Redis，否则存进程内存。审计触发器写入异常只发 WARNING，不阻断状态变更。
