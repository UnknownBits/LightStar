# 认证方案（BFF + 服务端会话）

## 一句话

**浏览器里没有任何 token。** 它只有一个 `HttpOnly` 的不透明会话 ID；
「你是谁、你能干什么」全部由服务端在每次请求时解析。

## 为什么不是「前端存 access token」

前端持有 token（`localStorage` / `sessionStorage` / 内存）的方案有三个绕不过去的坑：

| 问题 | 前端持 token | 本方案 |
| --- | --- | --- |
| XSS 能偷走凭证 | `localStorage` 里 JS 直接可读，一个注入点就长期失守 | `HttpOnly`，JS 完全读不到 |
| 登出/封禁不能立刻生效 | 无状态 JWT 只能等 `exp` 到期，或额外维护黑名单 | 删一条会话记录，下一次请求立即 401 |
| 续期逻辑散落在前端 | 要自己算 `exp`、排队刷新、并发去重、失败重试 | 服务端滑动续期，前端零逻辑 |

GitHub 网页端、多数服务端渲染站点走的就是后一条路：Cookie 里只放会话标识，
会话状态在服务端。差别只在存储介质（DB / Redis / 内存）与 Cookie 形态。

## 结构

```
浏览器                                    服务端
  │  POST /api/auth/login  ───────────────▶ 校验密码
  │  ◀──────── Set-Cookie: lightstar_session=<32B 随机>
  │                                            │ SessionStore（内存 / Redis）
  │  GET /api/auth/me  (自动带 Cookie) ──────▶ touch(sid) → user_id → 查库
  │  ◀────────────────────────────────────── { user, passkeys, stats }
```

关键点：

1. **会话 ID 是 32 字节 CSPRNG 随机值**，base64url 编码，不可猜测。
2. **Cookie 属性**：`HttpOnly`（防 XSS 读取）+ `SameSite=Lax`（挡跨站 POST）+
   `Path=/`；生产环境必须加 `Secure`（`COOKIE_SECURE=true`）。
   `Max-Age` 取 30 天绝对上限，而不是 7 天空闲上限：浏览器多保留几天无用 Cookie
   不会延长会话，空闲判定始终由服务端完成。
3. **滑动续期**：每次命中把 `last_seen` 推到当前时间，空闲 7 天失效；
   另有 30 天绝对上限，避免「一直在线 = 永不重新认证」。因此活跃用户最长可保持
   30 天登录，空闲超过 7 天则下一次请求立即要求重新登录。
4. **CSRF 双层防护**：`SameSite=Lax` + 写请求的 `Origin` 白名单校验。
   规则是「带了 `Origin` 就必须合法」，而不是「必须带 `Origin`」——
   后者会误伤部分浏览器的同源请求。
5. **即时吊销**：`logout` 删会话；改邮箱、删账户时 `revoke_user` 一次性踢掉该用户全部会话。
6. **设备管理**：`GET /api/auth/sessions` 列出当前用户的有效会话（设备名、登录/活跃时间、
   是否为当前设备）；`DELETE /api/auth/sessions/{id}` 可退出其他设备。当前设备只能走
   `logout`，避免误伤正在使用的会话。

## 用户数据存储

用户、通行密钥与笔记保存在 PostgreSQL 中，后端用 `sqlx` 直连（连接串来自服务端 `.env` 的 `DATABASE_URL`）。启动时自动执行 `server/migrations/` 下的迁移，表结构或数据库不可用会拒绝启动。旧的 WorkBuddy 云 PostgREST 接口已完全移除。

## 账户状态

`app_users.status` 有三个值：

| 状态 | 含义 | 登录与功能 |
| --- | --- | --- |
| `active` | 已启用 | 正常使用 |
| `unverified` | 未验证 | 正常使用，界面显示“未验证”提示 |
| `disabled` | 已禁用 | 登录被拒绝；已有会话在下一次请求时全部吊销 |

- 新注册账户默认 `unverified`；迁移前的历史账户统一置为 `active`。
- 状态目前是只读展示，不提供修改接口或界面按钮。管理员直接在数据库中变更：

```sql
-- 启用 / 验证账户
UPDATE app_users SET status = 'active' WHERE email = 'user@example.com';

-- 禁用账户
UPDATE app_users SET status = 'disabled' WHERE email = 'user@example.com';

-- 重新标记为未验证
UPDATE app_users SET status = 'unverified' WHERE email = 'user@example.com';
```

`AuthUser` 提取器每次请求只查 `status` 列；发现 `disabled` 后调用 `revoke_user` 吊销该用户全部会话并返回 403，因此禁用会在下一次请求生效，不依赖用户主动登出。

状态变化由 `0005_account_status_audit.sql` 的触发器统一写入 `audit_logs`（事件 `account_status_changed`，detail 含 `from` / `to` / `source`）。应用层更新时在同一事务里通过 `set_config` 传入操作者和来源 `app`；运维直接执行 SQL 同样留痕，此时 `actor_id` 为空、`source` 为 `database`。触发器内部吞掉审计写入异常并发出 `WARNING`，避免审计表故障阻断状态变更。

## 登录限流

密码登录与通行密钥登录共用 `LoginLimiter`，按「账户」与「来源 IP」双维度计数，失败次数与锁定放 Redis（未配置 `REDIS_URL` 时退回进程内存）：

- 15 分钟窗口内累计失败 5 次开始锁定；首次 30 秒，之后每继续失败一次翻倍，最长 15 分钟。
- 锁定期内直接返回 429 和 `Retry-After`；密码登录不再校验密码，通行密钥登录在验签前拒绝。
- 密码登录账户键为规范化邮箱哈希（`account`），通行密钥登录账户键为凭证所属用户 ID 哈希（`passkey:user`），两者隔离，避免一种登录方式的失败误锁另一种。
- 未知邮箱、未设置密码的账户同样计数，避免通过「是否被限流」推断账户是否存在。通行密钥登录找不到凭证时无法确定所属账户，仅计 IP 维度并返回通用 401。
- 通行密钥 `begin` 统一为发现式流程（不按邮箱查询或返回凭证列表）；`finish` 校验断言后还会强制 `response.userHandle` 与凭证所属用户一致，失败与计数器阻断同样计入限流。
- 任一登录方式成功后只清对应账户维度计数，保留 IP 维度，防止攻击者用自己名下账户重置来源 IP 计数。
- 来源 IP 优先取 `X-Forwarded-For` 最后一跳（Caddy 追加的真实来源），没有时使用 TCP 对端地址。
- Redis 故障时记录错误日志并放行（fail-open），限流组件不可用不应阻断所有正常登录。

## 邮箱验证

新注册账户为 `unverified`，但和 `active` 一样拥有完整功能。注册时自动生成 6 位验证码并尝试发送验证邮件；无论发送是否成功，注册都会成功。用户在「账户」页输入验证码，或点击「发送验证码」重新获取。

- 验证码存 Argon2 哈希，15 分钟有效，最多尝试 5 次；重发间隔 60 秒，每小时最多 5 封。
- 验证成功只把 `unverified` 改为 `active`，不会重新启用被管理员禁用的账户。
- 修改邮箱会把账户重置为 `unverified` 并要求重新验证；验证码只存哈希，接口永不返回明文。
- 邮件通道在「控制台 → 邮件设置」中配置，支持 SMTP 与通用邮件服务商 HTTP API；密钥用 `MAIL_SETTINGS_KEY` 加密后入库，接口只返回是否已设置。
- 开发环境若邮件通道不可用，验证码会打印到服务端日志（`warn` 级），方便本地联调。

### 第三方登录配置

- 控制台「账户体系 → 第三方登录」可配置 Microsoft（Entra ID / 个人 Microsoft 账户）OAuth 参数：启用开关、客户端 ID、客户端密钥、租户范围、回调地址与允许租户白名单；配置存入 `oauth_provider_settings`（迁移 `0008`）。
- 客户端密钥与邮件密钥共用 `MAIL_SETTINGS_KEY` 加密，接口只返回 `client_secret_set` 布尔值，绝不回显明文；保存时若密钥留空则保持原值。
- 配置管理接口需要 `oauth:settings:read` / `oauth:settings:write`（迁移 `0008` 授予 `admin`，`super` 按层级继承），更新动作写入审计事件 `oauth_settings_updated`（不含密钥）。
- 当前仅提供配置管理，微软登录、回调、账户绑定与 Token 校验尚未实现；完整方案见 [`microsoft-oauth.md`](./microsoft-oauth.md)。

### 授权（RBAC）

权限在每次请求时现算，不缓存：改权后下一次请求立即生效。

- 角色按层级继承：`user(10)` → `moderator(20)` → `admin(30)` → `super(40)`，高层级自动获得低层级的全部权限。
- 有效权限 = `(角色继承授权 ∪ 个人 allow) − 个人 deny`，**deny 恒胜**。
- 权限清单是唯一事实源（`permission_catalog`），写接口只接受目录中已存在的权限名，避免出现"配了但不生效"的幽灵权限。
- 管理员动作全部写入 `audit_logs`。

| 接口 | 需要权限 | 说明 |
| --- | --- | --- |
| `GET /api/permissions` | `user:permission:update` | 权限目录与角色清单 |
| `GET /api/permissions/{uid}` | `user:permission:update` | 某人的角色、覆盖与最终有效权限 |
| `PUT /api/permissions/{uid}` | `user:permission:update`（改角色时另需 `user:role:update`） | 原子替换角色与覆盖 |
| `DELETE /api/permissions/{uid}` | `user:permission:update` | 清空覆盖，保留角色 |
| `GET /api/users` | `user:read` | 用户列表；邮箱需 `user:email:read` 才返回 |
| `/api/admin/mail*` | `mail:settings:read` / `write` / `mail:test` | 邮件通道配置 |
| `GET /api/admin/oauth` | `oauth:settings:read` | 读取第三方登录配置；客户端密钥只返回是否已设置 |
| `PATCH /api/admin/oauth/{provider}` | `oauth:settings:write` | 更新第三方登录配置；客户端密钥只写不读，写入审计 `oauth_settings_updated` |
| `GET /api/admin/audit-logs` | `audit:read` | 只读查询审计日志；`event`、`user_id` 筛选，按 `id` 倒序游标分页 |

**层级保护**（纯应用层，不需要数据库触发器）：

- 只能修改角色层级**严格低于**自己的用户；
- 不能修改自己（super 因此也降不了自己）；
- 只能授予自己拥有的权限，且只能设置严格低于自己的角色；
- 降级最后一个具备管理能力的账户会被拒绝。

由此 `super` 天然不可降级、不可删除：系统里不存在比它更高的角色。

### 审计日志查询

`GET /api/admin/audit-logs` 需要 `audit:read`（迁移 `0007` 授予 `admin`，`super` 按层级继承）。接口只读，不提供修改或删除入口：

- `event`：精确匹配事件名（小写字母、数字、下划线，最长 64 字符）。
- `user_id`：UUID，同时匹配 `actor_id` 与 `target_id`，既可查某位操作者的行为，也可查以某用户/对象为目标的事件（如账户状态变更）。
- `limit`：每页数量，默认 30，最大 100。
- `cursor`：上一页最后一条的 `id`，按 `id DESC` 向更早的记录翻页。

控制台「安全审计 → 审计日志」面板提供只读表格，支持按事件与用户/目标 ID 筛选及「加载更多」。

### 根账户（super）

首次启动时，若 `user_roles` 中还没有 `super`：

1. 生成随机初始密码，用 `SUPER_EMAIL` 创建账户（`active` + 邮箱已标记验证）；
2. 把随机密码打印到标准输出，**只显示这一次**。

已有同邮箱账户时只提升角色、**绝不覆盖密码**（避免改环境变量接管账号）。忘记密码时在服务器执行：

```bash
lightstar-server reset-password
```

该命令只重置 super 账户、不接受任何参数，并会吊销该账户的全部既有会话。

### 邮箱验证相关接口

| 接口 | 说明 |
| --- | --- |
| `POST /api/auth/email/send` | 给当前登录用户发送验证码 |
| `POST /api/auth/email/verify` | 提交 6 位验证码 |
| `GET/PATCH /api/admin/mail` | 读取/更新邮件通道配置 |
| `POST /api/admin/mail/test` | 发送测试邮件 |
| `GET /api/admin/oauth` | 读取第三方登录配置列表（当前仅 Microsoft） |
| `PATCH /api/admin/oauth/{provider}` | 更新指定第三方登录配置 |

## 代码位置

| 文件 | 职责 |
| --- | --- |
| `server/src/db.rs` | PostgreSQL 连接池与启动迁移 |
| `server/src/repo/` | 按领域拆分的 SQL 读写（用户、授权、邮件、OAuth 配置、通行密钥、笔记、审计） |
| `server/src/secret.rs` | 控制台敏感设置加解密（邮件密钥 / OAuth 客户端密钥，XChaCha20Poly1305） |
| `server/migrations/` | 数据库表结构迁移（含 `0005` 状态变更审计触发器、`0008` 第三方登录配置与权限） |
| `server/src/session/` | `SessionStore`：`mod.rs` 对外入口，`memory.rs` / `redis.rs` 双后端，含单元与 Redis 集成测试 |
| `server/src/flow.rs` | `FlowStore`：WebAuthn 挑战，内存 / Redis 双后端，一次性消费 |
| `server/src/passkey.rs` | WebAuthn 注册 / 断言校验：ES256 / RS256 / EdDSA（Ed25519），仅接受 attestation = none |
| `server/src/login_limit.rs` | `LoginLimiter`：登录失败限流，内存 / Redis 双后端 |
| `server/src/redis_conn.rs` | 共享 Redis 连接，启动时 `PING` 验活 |
| `server/src/auth.rs` | 密码哈希、Cookie 读写、`AuthUser` 提取器 |
| `server/src/api/` | 按功能拆分：`account.rs` / `passkeys.rs` / `notes.rs` / `misc.rs`，`common.rs` 放共用会话逻辑 |
| `server/src/routes.rs` | 路由表、CORS、`csrf_guard` 来源校验、静态文件 |
| `server/src/main.rs` | 启动装配、ConnectInfo、Ctrl-C / SIGTERM 优雅退出 |
| `front/src/api.ts` | 只发 `credentials: 'include'`，无 token 管道 |
| `front/src/stores/auth.ts` | 只保存展示用的 `user`，无凭证 |
| `front/src/views/AccountView.vue` | 账户设置；「密码」页含「我的设备」卡片 |

## 已移除的东西

- `jsonwebtoken` 依赖与全部 JWT 签发/解析代码
- `Authorization: Bearer` 请求头链路
- `access token` / `refresh token` 双令牌与前端续期（`ensureFreshToken`、`refreshOnce`）
- `localStorage` 中的 `lightstar.token`
- `token_version` 字段的「踢人」职责（改由会话存储承担，语义更直接）
- `.env` 中的 `JWT_SECRET`

## 会话存储

`SessionStore` 有两个后端，接口完全一致：

| 后端 | 开启方式 | 特点 |
| --- | --- | --- |
| 内存 | 默认（未配置 `REDIS_URL`） | 零依赖，单实例开发；重启掉线 |
| Redis | `REDIS_URL=redis://...` | 多实例共享；重启不掉线；支持 `rediss://` 与密码 |

Redis key 设计（统一前缀 `lightstar`）：

- `lightstar:session:<sid>`：Hash，字段 `user_id / handle / device / created_at / last_seen`，
  TTL = 7 天，每次命中请求刷新。
- `lightstar:user:<user_id>:sessions`：Hash，字段 `公开句柄 -> sid`，TTL = 30 天，
  用于设备列表和按句柄吊销；列表时顺手清理过期索引。
- `lightstar:login:fail:account:<sha256>` / `lightstar:login:fail:ip:<ip>` / `lightstar:login:fail:passkey:user:<sha256>`：String 失败计数，
  TTL = 15 分钟；对应 `:lock` 键存在时表示处于锁定，TTL 为剩余锁定秒数。

`created_at` 在代码里强制 30 天绝对上限：即使会话一直活跃、Redis TTL 一直续期，
超过 30 天仍会失效。Redis 连接失败时服务拒绝启动；运行期存储故障返回 **503** 而不是 401，
避免把基础设施故障误报成「登录过期」。

## WebAuthn 挑战存储

`FlowStore` 与会话存储一样有内存 / Redis 双后端，二者共用同一条 Redis 连接：

| 后端 | 开启方式 | 特点 |
| --- | --- | --- |
| 内存 | 默认（未配置 `REDIS_URL`） | 零依赖，单实例开发 |
| Redis | `REDIS_URL=redis://...` | 多实例共享，负载均衡无需粘性会话 |

- key：`lightstar:webauthn:<flow_id>`，String（JSON），TTL = 5 分钟。
- 消费使用 `GETDEL`，原子地「取出并删除」，同一挑战无法重放。
- 存储故障返回 **503**（`flow_store_unavailable`），不会误报成「流程已过期」。
- `GETDEL` 需要 Redis 6.2+。

挑战只在一次注册 / 登录握手期间存在，不落库，过期由 TTL 自动清理。

内存后端只适合本地开发。生产多实例请配置 Redis：会话与 WebAuthn 挑战都会共享，
重启不掉线，也不需要粘性会话。

## WebAuthn 实现边界

通行密钥协议校验位于 `server/src/passkey.rs`，支持 ES256、RS256 与 EdDSA（Ed25519），仅接受 `attestation = none`，不做证书链信任校验；注册阶段校验完整 COSE 公钥结构与非空凭证 ID，登录统一走发现式流程并强制校验 `userHandle`，失败接入 IP / 用户双维度限流。算法兼容矩阵、校验流程、安全审计结论与 `webauthn-rs` 迁移评估见 [`webauthn.md`](./webauthn.md)。
