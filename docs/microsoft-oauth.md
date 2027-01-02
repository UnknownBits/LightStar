# 微软 OAuth 接入方案（Microsoft Entra ID / OIDC）

> 状态：控制台配置管理已实现（迁移 `0008_oauth_settings.sql`、管理端 API 与 `OAuthPanel`）；微软登录、回调、账户绑定与 Token 校验尚未实现。实现登录流程时请同步更新本文状态、README 配置说明与 `docs/auth-bff.md`。

## 1. 背景与目标

当前 LightStar 使用 BFF 模式的服务端会话：浏览器只持有 `HttpOnly` 的 `lightstar_session` Cookie，登录方式包括邮箱密码与 WebAuthn 通行密钥。登录页已经绘制了“微软”“Google”“微信”等第三方登录按钮，但仅为占位提示，微软登录路由尚未实现。控制台已提供“账户体系 → 第三方登录”配置页，可保存 Microsoft OAuth 客户端参数（客户端密钥加密存库、只返回是否已设置），对应表 `oauth_provider_settings` 与迁移 `0008_oauth_settings.sql`。

本方案接入 **Microsoft identity platform（Microsoft Entra ID，含个人 Microsoft 账户）**，基于 OIDC v2.0 授权码流程：

- 登录页“微软”按钮跳转微软完成认证，成功后建立现有 `lightstar_session` 会话。
- 首次登录且邮箱未被占用时自动注册普通 `user` 账户。
- 已登录用户可在账户设置中绑定 / 解绑微软账户。
- 不把微软 `access_token`、`refresh_token` 或 `id_token` 保存到数据库或下发给前端。
- 本地 RBAC 与权限体系保持不变，不映射微软组织角色或用户组。

非目标（首期不做）：

- 不接入 Google、微信等其他第三方登录（但数据表按 `provider` 设计，便于后续复用）。
- 不通过 Microsoft Graph 同步头像、通讯录、组织架构或角色。
- 不使用刷新令牌长期代表用户调用微软 API。
- 不替代现有密码、通行密钥、邮箱验证与审计体系。

## 2. 方案选型

采用 **OIDC 授权码流程 + PKCE（Authorization Code + PKCE）**，由后端作为机密客户端（confidential client）完成授权码交换与 ID Token 校验。

| 方案 | 结论 | 原因 |
| --- | --- | --- |
| 后端授权码 + PKCE | **采用** | `client_secret` 只在服务端；授权码一次性且绑定 PKCE；可校验 ID Token 后复用现有服务端会话 |
| 前端隐式流程 / `id_token` 模式 | 不采用 | Token 暴露在浏览器 URL 或 JS 内存，无法满足 BFF 不落地 Token 的原则，且微软已不推荐隐式流程 |
| 前端拿 Token 再换自研会话 | 不采用 | 多出一套前端 Token 生命周期与泄露面，不符合现有服务端会话架构 |
| 用微软邮箱直接合并本地账户 | 不采用 | 邮箱可变、可能跨租户重名；直接合并会造成账户接管风险 |

选择服务端完成回调的原因：

1. `client_secret`、授权码、PKCE `code_verifier`、微软 Token 始终只存在于服务端。
2. 回调成功直接复用现有 `start_session` / Cookie 会话，登录、会话吊销、设备管理、权限校验全部保持一套逻辑。
3. 回调失败统一 302 回前端登录页并携带错误码，用户看到中文提示，不暴露内部细节。

## 3. 总体流程

```text
浏览器                             LightStar 后端                      Microsoft
  │                                     │                                 │
  │ 点击“微软登录”                       │                                 │
  │ GET /api/auth/microsoft/start        │                                 │
  │ ───────────────────────────────────▶│ 生成 state、nonce、PKCE verifier │
  │                                     │ 写入一次性 state 存储 + Cookie    │
  │ 302 到 Microsoft authorize          │                                 │
  │ ◀───────────────────────────────────│                                 │
  │ ─────────────────────────────────────────────────────────────────────▶│
  │                       用户选择 / 登录微软账户并同意权限                   │
  │ ◀─────────────────────────────────────────────────────────────────────│
  │ GET /api/auth/microsoft/callback?code=...&state=...                    │
  │ ───────────────────────────────────▶│ 校验 state、Cookie、PKCE         │
  │                                     │ 服务端 POST 换 Token ───────────▶│
  │                                     │ 校验 ID Token 签名与声明          │
  │                                     │ 解析 (tid, oid) 与邮箱            │
  │                                     │ 查/建本地用户与 OAuth 身份        │
  │                                     │ 检查账户状态，创建会话            │
  │ 302 回前端目标路径（Set-Cookie）      │                                 │
  │ ◀───────────────────────────────────│                                 │
```

## 4. Azure 应用注册

在 Microsoft Entra 管理中心创建应用注册：

1. **支持的账户类型**
   - 社区公开站点推荐：`AzureADandPersonalMicrosoftAccount`（组织账户 + 个人 Microsoft 账户，对应 `/common`）。
   - 仅个人账户：`PersonalMicrosoftAccount`（对应 `/consumers`）。
   - 仅本组织：`MyOrg`（对应 `/organizations` 或具体租户 ID）。

2. **重定向 URI**
   - 平台选择 **Web**，关闭隐式授权（ID Token / Access Token 隐式模式）。
   - 生产：`https://<domain>/api/auth/microsoft/callback`
   - 本地 Vite 开发：`http://localhost:5173/api/auth/microsoft/callback`（经 Vite `/api` 代理到后端 `127.0.0.1:8080`）
   - 本地 Docker / 直接访问后端：`http://localhost:8080/api/auth/microsoft/callback`
   - 回调地址由管理员在控制台「账户体系 → 第三方登录」填写；生产必须使用 HTTPS，并与 Azure 注册值完全一致（不允许带查询参数或片段）。

3. **客户端密钥**
   - 首期使用 Client Secret；生产也可改用证书（客户端断言），实现时需评估配置与轮换复杂度。
   - 密钥在控制台填写后使用共享密钥 `MAIL_SETTINGS_KEY` 加密存入 `oauth_provider_settings.client_secret_enc`，接口不会回显；轮换时填写新密钥覆盖即可。
   - 记录密钥过期时间并纳入运维提醒，避免过期导致全部微软登录失败。

4. **API 权限**
   - Microsoft Graph 委派权限：`openid`、`profile`、`email`；如需要 Graph `/me` 兜底补全邮箱，再勾选 `User.Read`。
   - 默认无需管理员同意；如果租户策略限制用户同意，则由管理员在租户内完成授权。

5. **本地与生产配置**
   - OAuth 参数在控制台配置并存库，不需要再写 `MICROSOFT_*` 环境变量；本地与生产共用同一套表结构。
   - 仅需在 `server/.env` / `deploy/.env` 配置 `MAIL_SETTINGS_KEY`（32 字节 base64），用于加密保存 OAuth 客户端密钥与邮件密钥；生产同时确认 `COOKIE_SECURE=true` 且站点为 HTTPS。
   - `.env`、`deploy/.env.local` 均不提交仓库；示例模板只保留空值。

## 5. 控制台配置与配置项

OAuth 配置存于 `oauth_provider_settings`（迁移 `0008_oauth_settings.sql`），由控制台「账户体系 → 第三方登录」或管理接口维护，保存后生效，无需为 OAuth 单独配置环境变量。客户端密钥与邮件密钥共用 `MAIL_SETTINGS_KEY` 加密。

| 配置项 | 数据库列 | 默认值 | 说明 |
| --- | --- | --- | --- |
| 启用开关 | `enabled` | `false` | 启用前必须已填写客户端 ID、客户端密钥与回调地址 |
| 客户端 ID | `client_id` | 空 | Azure 应用（客户端）ID，必须为合法 UUID |
| 客户端密钥 | `client_secret_enc` | `NULL` | 加密密文（`v1:<nonce>:<ciphertext>`）；接口只返回 `client_secret_set` |
| 租户范围 | `tenant` | `common` | 授权与 Token 端点使用的租户段：`common`、`consumers`、`organizations` 或租户 UUID |
| 回调地址 | `redirect_uri` | 空 | 必须为绝对 URL，路径固定为 `/api/auth/microsoft/callback`；除本地 `localhost` / `127.0.0.1` / `::1` 外必须 HTTPS；不允许用户名密码、查询参数或 `#` 片段 |
| 允许租户 | `allowed_tenants` | 空 | 逗号分隔的租户 ID 白名单（保存时规范化去重）；空表示不额外限制；个人账户固定消费者租户为 `9188040d-6c67-4c5b-b112-36a304b66dad` |

管理接口与权限：

- `GET /api/admin/oauth`：需要 `oauth:settings:read`，返回 `{ "providers": [...] }`；每个 provider 仅包含配置字段与 `client_secret_set` 布尔值，绝不返回明文。
- `PATCH /api/admin/oauth/{provider}`：需要 `oauth:settings:write`（当前仅 `microsoft`），按字段部分更新。密钥字段 `client_secret` 省略或为 `null` 表示保持不变，空字符串表示清除，非空表示替换；更新写入审计事件 `oauth_settings_updated`，详情不含密钥。
- `oauth:settings:read` / `oauth:settings:write` 由迁移 `0008` 授予 `admin`，`super` 按角色层级继承；其他角色可通过个人 allow 获得。
- 控制台入口为「账户体系 → 第三方登录」，对应组件 `front/src/components/console/OAuthPanel.vue`。

启用与校验规则（服务端在保存时校验）：

- `enabled = true` 时，`client_id`、已保存的客户端密钥与 `redirect_uri` 必须齐全，否则返回 400。
- 保存密钥需要服务器配置 `MAIL_SETTINGS_KEY`；未配置时拒绝保存，避免把明文写入数据库。
- `client_id` 必须为 UUID；`tenant` 只允许 `common`、`consumers`、`organizations` 或租户 UUID。
- 若 `tenant` 为具体租户 UUID 且配置了 `allowed_tenants`，两者必须一致；`allowed_tenants` 每项必须为 UUID。
- 未启用时（登录流程实现后）：`GET /api/auth/providers` 不返回 `microsoft`；前端不显示可点击入口；直接访问 start / callback 时 302 回 `/auth/login?oauth_error=oauth_disabled`。
- 回调地址不根据请求 `Host` 动态拼接，避免代理 Host 头注入或与 Azure 注册不一致。

## 6. 数据模型

迁移 `0008_oauth_settings.sql` 已创建 `oauth_provider_settings` 与配置权限；身份表拟在后续迁移 `server/migrations/0009_oauth_identities.sql` 中新增：

```sql
CREATE TABLE IF NOT EXISTS user_oauth_identities (
    id                  BIGSERIAL PRIMARY KEY,
    user_id             UUID NOT NULL REFERENCES app_users(id) ON DELETE CASCADE,
    provider            TEXT NOT NULL CHECK (provider IN ('microsoft')),
    provider_tenant_id  TEXT NOT NULL,
    provider_subject    TEXT NOT NULL,
    provider_email      TEXT,
    provider_name       TEXT,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT now(),
    last_login_at       TIMESTAMPTZ,
    CONSTRAINT user_oauth_identities_identity_key
        UNIQUE (provider, provider_tenant_id, provider_subject),
    CONSTRAINT user_oauth_identities_user_provider_key
        UNIQUE (provider, user_id)
);

CREATE INDEX IF NOT EXISTS user_oauth_identities_user_idx
    ON user_oauth_identities (user_id);
```

设计说明：

- **身份唯一键必须是 `(provider, provider_tenant_id, provider_subject)`**，其中微软身份取 ID Token 的 `(tid, oid)`：
  - `oid` 是用户在租户内的不可变对象 ID，优先于 `sub` 使用；`sub` 是应用维度的 pairwise 标识，不作为首选。
  - 绝不能使用邮箱或 `preferred_username` 作为绑定唯一键：邮箱在微软侧可能变更，且不同租户可能存在相同邮箱。
- 一个本地用户首期只允许绑定一个微软账户（`UNIQUE (provider, user_id)`）；后续如需允许同一用户绑定多个微软账户，再通过迁移去掉该约束。
- `provider_email` / `provider_name` 仅保存微软返回的展示快照，可用于账户页显示，不参与登录匹配与授权判断。
- 用户注销账户时依赖 `ON DELETE CASCADE` 自动清理身份记录。
- 新用户自动注册时：
  - `email` 使用通过校验并规范化为小写的微软邮箱；`app_users` 已要求邮箱小写。
  - `password_hash = NULL`，`status = 'unverified'`，`email_verified_at = NULL`，与现有邮箱注册默认状态保持一致；是否将微软返回邮箱标记为已验证首期保持保守，不自动标记。
  - `display_name` 取 `name` / `displayName`，清洗后截断至现有 32 字符上限，缺失时回退为邮箱前缀。

## 7. 后端设计

### 7.1 模块划分

相关模块（已实现配置管理，其余待实现）：

| 文件 | 职责 |
| --- | --- |
| `server/src/secret.rs` | **已实现**：控制台敏感设置加解密（邮件密钥 / OAuth 客户端密钥，XChaCha20Poly1305） |
| `server/src/api/oauth.rs` | **已实现**：管理端配置接口 `GET /api/admin/oauth`、`PATCH /api/admin/oauth/{provider}`；登录流程的 providers / start / callback / link / unlink 待实现（可另建 `api/oauth_auth.rs`） |
| `server/src/repo/oauth.rs` | **已实现**：配置读写；待扩展身份查询、创建、绑定、解绑及事务处理 |
| `server/src/oauth/mod.rs` | 计划：OAuth 通用错误码、state 存储、PKCE 生成、Provider 抽象 |
| `server/src/oauth/microsoft.rs` | 计划：微软端点、authorize URL、Token 交换、ID Token / JWKS 校验、邮箱解析 |
| `server/src/oauth/state.rs` | 计划：OAuth 一次性状态：内存 / Redis 双后端（也可扩展 `FlowStore`） |

实现登录流程时，运行时配置从 `oauth_provider_settings` 读取，不再引入 `MICROSOFT_*` 环境变量。

依赖评估：

- 已有 `reqwest 0.12`（rustls + json）、`sha2`、`base64`、`url`、`rand`，足以完成 discovery / JWKS 获取、PKCE 与签名校验。
- ID Token 验签建议优先评估引入 `jsonwebtoken`（RS256 + `kid`），或尝试 `openidconnect`：
  - 微软 `/common` 的 discovery 文档中 `issuer` 是模板 `https://login.microsoftonline.com/{tenantid}/v2.0`，某些 OIDC 库的严格 issuer 预校验会失败，需要验证是否支持自定义 issuer 校验。
  - 无论选择哪个库，都必须对 `iss`、`tid`、`aud`、`nonce`、`exp`、`nbf` 做显式校验，不能只依赖库默认值。
- 测试中允许通过配置或注入方式替换 authority / JWKS URL，使用本地 mock 服务，避免单测依赖真实微软网络。

### 7.2 端点与 ID Token 校验

微软端点（v2.0）：

- 授权端点：`https://login.microsoftonline.com/{tenant}/oauth2/v2.0/authorize`
- Token 端点：`https://login.microsoftonline.com/{tenant}/oauth2/v2.0/token`
- 发现文档：`https://login.microsoftonline.com/{tenant}/v2.0/.well-known/openid-configuration`
- JWKS：优先使用发现文档返回的 `jwks_uri`

授权请求参数：

| 参数 | 值 |
| --- | --- |
| `client_id` | `oauth_provider_settings.client_id` |
| `response_type` | `code` |
| `redirect_uri` | `oauth_provider_settings.redirect_uri` |
| `response_mode` | `query` |
| `scope` | `openid profile email`（启用 Graph 兜底时追加 `User.Read`） |
| `state` | 随机 state |
| `nonce` | 随机 nonce |
| `code_challenge` / `code_challenge_method` | PKCE S256 |
| `prompt` | 可选 `select_account`，避免浏览器自动选中错误账户 |

Token 交换参数：`grant_type=authorization_code`、`code`、`redirect_uri`、`client_id`、`client_secret`、`code_verifier`、`scope`。Token 交换请求禁用跟随未知重定向；请求/响应 body 不写日志。

ID Token 校验规则：

1. 头部 `alg` 只允许 `RS256`，拒绝 `none` 与其他算法；按 `kid` 在 JWKS 中查找公钥。
2. 校验签名；JWKS 在进程内缓存（例如 24 小时），遇到未知 `kid` 时刷新一次并设置刷新冷却，避免被恶意 `kid` 触发高频外呼。
3. `aud` 必须等于配置的 `client_id`（若为数组，必须仅包含该值或按严格规则匹配）。
4. `iss` 必须等于 `https://login.microsoftonline.com/{tid}/v2.0`；`tid` 从已验签的 Token 中读取，不能无条件信任未验证声明做授权判断。
5. 校验 `exp`、`nbf`（允许约 60 秒时钟偏差），`iat` 异常时记录但不作为唯一依据。
6. `nonce` 必须与发起授权时保存的 nonce 完全一致。
7. 租户策略：
   - `tenant = common`：允许组织租户与个人消费者租户；个人账户 `tid` 为 `9188040d-6c67-4c5b-b112-36a304b66dad`。
   - `consumers`：只允许个人消费者租户。
   - `organizations`：只允许组织租户，不接受消费者租户。
   - 具体租户 UUID：只允许该租户。
   - `allowed_tenants` 非空时，`tid` 必须命中白名单。
8. `oid` 必填；`tid` 必填；缺失时拒绝并记录不含 Token 的错误日志。

身份资料解析：

- 邮箱优先级：ID Token 的 `email` → 若启用 Graph 则调用 `/me` 取 `mail` / `userPrincipalName` → 仅当 `preferred_username` 符合邮箱格式时作为兜底。
- 邮箱校验格式后去空白并转小写；缺失或非法时返回 `oauth_email_missing` / `oauth_email_invalid`。
- 显示名优先级：`name` → Graph `displayName` → 邮箱前缀，截断至 32 字符。
- Graph 的 `access_token` 仅用于本次回调的可选 `/me` 查询，不写入数据库、不写日志、不返回前端。

### 7.3 State、Nonce 与 PKCE

建议复用现有 `FlowStore` 模式（内存 / Redis 双后端），新增独立 `OAuthStateStore` 或为 `FlowStore` 增加泛型状态类型；不要复用 WebAuthn 的 key 前缀，使用如 `lightstar:oauth:state:<state_hash>`。

每次 `start` 生成并保存：

- `state`：32 字节 CSPRNG 随机值，base64url；URL 查询参数传递，存储 key 使用其哈希。
- `state_cookie`：独立的 32 字节随机值，写入 `lightstar_oauth_state` Cookie；服务端只保存其哈希，回调时与 URL 中的 state 记录做常量时间比较。Cookie 属性：`HttpOnly`、`SameSite=Lax`、`Path=/api/auth/microsoft`、`Max-Age=600`、`Secure` 跟随 `COOKIE_SECURE`。
- `code_verifier`：PKCE verifier；`code_challenge = BASE64URL(SHA256(verifier))`。
- `nonce`：ID Token 校验用。
- `mode`：`login` 或 `link`。
- `link_user_id`：仅 `link` 模式保存。
- `redirect`：清洗后的站内跳转路径。
- `created_at`。

存储 TTL 建议 10 分钟（600 秒）。回调时必须：

1. 先校验 URL 中是否带 `state`、`error` 等参数。
2. 读取并**原子消费** state（Redis `GETDEL` / 内存删除），重复回调、过期或不存在一律拒绝。
3. 比对 Cookie 与 state 记录中的 Cookie 哈希。
4. 清空 `lightstar_oauth_state` Cookie。
5. 再执行 Token 交换；state 一旦消费不可重放。

`redirect` 参数只允许站内路径：

- 必须以单个 `/` 开头，拒绝 `//`、反斜杠、控制字符、包含协议或主机的绝对 URL。
- 建议通过相对配置站点 origin 的 URL 解析后要求同源，并限制长度（如 512 字符）。
- 拒绝 `/api/` 开头路径；非法时回退到 `/`。

### 7.4 路由设计

| 方法 | 路径 | 鉴权 | 说明 |
| --- | --- | --- | --- |
| `GET` | `/api/auth/providers` | 公开 | 返回已启用的第三方登录方式，如 `{"providers":["microsoft"]}` |
| `GET` | `/api/auth/microsoft/start` | 公开 | 发起登录，支持 `?redirect=<站内路径>`，302 到微软 |
| `GET` | `/api/auth/microsoft/callback` | 公开（依赖 state） | 微软统一回调，根据 state 中 `mode` 区分登录与绑定 |
| `GET` | `/api/auth/microsoft/link/start` | 已登录 | 发起账户绑定，state 绑定当前用户 |
| `GET` | `/api/auth/oauth/identities` | 已登录 | 返回当前用户自己的第三方绑定列表（含微软邮箱/显示名/绑定时间/最近登录） |
| `DELETE` | `/api/auth/oauth/{provider}` | 已登录 | 解绑当前用户的指定第三方身份 |

说明：

- 登录与绑定复用同一个回调路径，靠服务端 state 中的 `mode` 区分，不把模式放在 URL 明文参数中。
- 解绑接口只接受已启用的 provider 标识；写请求继续走现有 `csrf_guard` 的 `Origin` 校验。
- 回调失败统一 302 到 `/auth/login?oauth_error=<code>`（可保留合法 `redirect` 供后续登录返回）；成功 302 到合法 `redirect` 或 `/`。
- `start` 与 `callback` 按来源 IP 做轻量限流（参考现有 `LoginLimiter` 的 IP 提取与内存 / Redis 后端）；OAuth 失败不混入密码 / 通行密钥的账户锁定桶，避免一种登录方式误锁另一种。

### 7.5 回调处理逻辑

回调步骤：

1. 如果微软返回 `error`（如用户取消授权），映射为 `oauth_denied`，清理 state/Cookie 后跳回登录页。
2. 读取并消费 state，校验 Cookie、PKCE 所需 verifier、`mode`、`link_user_id`。
3. 服务端请求 Token 端点，检查响应状态与 `id_token` 存在。
4. 按 7.2 校验 ID Token 并解析身份。
5. 按模式处理：
   - **login**：
     - 按 `(provider, tenant_id, oid)` 查身份表；存在则取关联用户，更新 `last_login_at`。
     - 身份不存在时，先解析邮箱：
       - 邮箱缺失或非法：返回 `oauth_email_missing` / `oauth_email_invalid`。
       - 邮箱已被本地账户占用（大小写不敏感）：**不自动合并**，返回 `oauth_account_exists`，提示用户先用原密码或通行密钥登录，再到账户设置绑定微软账户。
       - 邮箱未被占用：事务内创建 `app_users`（无密码、`unverified`）与身份记录，审计 `oauth_registered`。
     - 若并发回调导致唯一约束冲突：回滚后按身份重新查询；若身份已被并发请求创建则走已绑定登录；若邮箱冲突则返回 `oauth_account_exists`。
     - 检查用户状态：`disabled` 拒绝登录并吊销该用户全部会话（与现有密码 / 通行密钥逻辑一致）。
     - 通过现有 `start_session` 创建全新会话，写 Cookie，更新 `app_users.last_login_at` 与身份 `last_login_at`，审计 `oauth_login`。
   - **link**：
     - 必须存在当前登录会话，且会话用户等于 state 中 `link_user_id`；不一致返回 `oauth_session_mismatch`。
     - 若身份已绑定当前用户，可视为幂等成功或返回明确提示；若身份已绑定其他用户，返回 `oauth_identity_bound`。
     - 若当前用户已绑定微软账户，返回 `oauth_already_linked` 或允许替换需单独确认；首期直接拒绝更简单。
     - 写入身份记录，不创建新会话，审计 `oauth_link`。
6. 成功与失败分支都确保清理一次性 state 与 Cookie；错误不回显原始 Token / 微软错误体。

### 7.6 解绑与最后登录方式

`DELETE /api/auth/oauth/{provider}`：

- 仅允许解绑当前用户自己的身份；身份不存在返回 404。
- **必须至少保留一种可登录凭据**：密码、通行密钥或其他 OAuth 身份。若解绑后该用户既无密码、无通行密钥、也无其他 OAuth 绑定，返回 `409 last_auth_method`。
- 解绑成功后审计 `oauth_unlinked`（`actor_id = target_id = user_id`，detail 含 provider / tenant_id / oid，不含 Token）。
- 解绑不自动吊销当前会话；如未来有安全需求可在敏感绑定变化后轮换会话 ID。

### 7.7 审计与账户兼容

审计事件建议：

| 事件 | 触发 | detail（示例） |
| --- | --- | --- |
| `oauth_registered` | 首次微软登录自动注册 | `{"provider":"microsoft","tenant_id":"...","oid":"..."}` |
| `oauth_login` | 已绑定微软身份登录 | 同上 |
| `oauth_link` | 绑定微软账户 | 同上 |
| `oauth_unlink` | 解绑微软账户 | 同上 |

禁止在审计 detail 与日志中记录 `code`、`client_secret`、`access_token`、`refresh_token`、`id_token` 或完整请求体。

现有逻辑调整：

- 密码登录失败提示“该账户未设置密码，请使用通行密钥登录”改为“该账户未设置密码，请使用通行密钥或微软账户登录”。
- `PublicUser` 增加 `oauth_providers: Vec<String>`（仅 provider 列表，用于登录方式摘要与前端提示）；微软邮箱、显示名等详情通过 `GET /api/auth/oauth/identities` 仅返回给本人。
- 账户状态 `disabled` 的用户禁止通过微软登录；若已有会话，继续由现有 `AuthUser` 在下一次请求时吊销。
- 会话设备管理、Cookie 续期、权限快照等全部复用现有实现。

已知兼容缺口（实施前需确认处理方式）：

1. **OAuth 自动注册账户没有密码**，现有删除账户接口要求当前密码校验，因此这类用户无法注销账户。建议新增“无密码账户设置初始密码”的入口（或单独设计注销验证流程），至少前端不能展示必然失败的注销操作。
2. **修改密码**：现有系统没有修改密码接口；无密码的微软用户如需密码登录，需要同样通过设置初始密码解决。

## 8. 前端设计

### 8.1 登录页 `front/src/views/LoginView.vue`

- 挂载时请求 `GET /api/auth/providers`，仅当返回包含 `microsoft` 时启用微软按钮。
- 将现有 `chooseThirdParty('微软')` 占位提示改为跳转：
  ```ts
  const redirect = typeof route.query.redirect === 'string' ? route.query.redirect : '/'
  window.location.assign(`/api/auth/microsoft/start?redirect=${encodeURIComponent(redirect)}`)
  ```
- 页面挂载时读取 `route.query.oauth_error`，映射为中文错误提示并用 `UAlert variant="error"` 展示；必要时用 `router.replace` 清掉错误 query，避免刷新重复提示。
- 保留密码登录、通行密钥自动填充与注册入口；Google / 微信占位按钮保持禁用或“暂未开放”，不产生误导。
- 微软按钮沿用现有布局与中尺寸 `UButton`。

错误码映射示例：

| 错误码 | 中文文案 |
| --- | --- |
| `oauth_account_exists` | 该邮箱已注册本地账户，请先使用密码或通行密钥登录，再到账户设置中绑定微软账户 |
| `oauth_identity_bound` | 该微软账户已绑定其他用户 |
| `oauth_email_missing` / `oauth_email_invalid` | 微软账户未提供可用邮箱，请换一个账户或使用其他登录方式 |
| `oauth_denied` | 已取消微软授权 |
| `oauth_disabled` | 微软登录暂未开启 |
| `oauth_session_mismatch` | 当前登录状态已变化，请重新登录后再绑定 |
| 其他 / 未知 | 微软登录失败，请重试 |

### 8.2 账户页 `front/src/views/AccountView.vue`

- 侧边导航新增“第三方登录”分组（建议 `oauth` section），展示微软绑定卡片：
  - 未绑定：显示“绑定微软账户”按钮，跳转 `/api/auth/microsoft/link/start`。
  - 已绑定：显示微软邮箱 / 显示名、绑定时间、最近登录时间，以及“解绑”按钮。
  - 解绑前使用 `UModal` 二次确认；解绑失败（如 `last_auth_method`）展示后端返回的中文错误。
- 登录方式摘要从“邮箱 + 密码 / 通行密钥”扩展为包含“微软账户”；当账户只有微软登录方式时，明确提示并阻止解绑最后一个登录方式。
- 绑定成功后返回账户页，调用 `auth.bootstrap()` 刷新 `PublicUser.oauth_providers` 与绑定列表。
- 如首个实现包含“设置初始密码”，在密码区域为 `has_password = false` 的用户提供入口。

### 8.3 API 与 Store

- `front/src/api.ts`：
  - 增加 `getAuthProviders(): Promise<{ providers: string[] }>`
  - 增加 `listOAuthIdentities()`
  - 增加 `unlinkOAuth(provider: string)`
  - `PublicUser` 类型增加 `oauth_providers?: string[]`
- `front/src/stores/auth.ts`：
  - 增加 provider 列表加载与解绑封装，保持现有错误处理与 `bootstrap()` 流程。
- 身份绑定数据只在已登录账户接口返回，不进入公开用户主页与用户列表。

## 9. 安全清单

- [ ] 授权码只在服务端换取 Token，前端接触不到 `client_secret` 与微软 Token。
- [ ] 使用 PKCE S256 + 高熵 `state` + 一次性 state 存储 + 独立 HttpOnly state Cookie 绑定。
- [ ] 校验 ID Token 的 RS256 签名、`kid`、`aud`、`iss`、`tid`、`exp`、`nbf`、`nonce`，拒绝未知算法。
- [ ] JWKS 缓存并限制未知 `kid` 刷新频率。
- [ ] 身份唯一键使用 `(provider, tenant_id, oid)`，不使用邮箱合并账户。
- [ ] 已有邮箱冲突时不自动绑定，必须登录后显式绑定。
- [ ] `redirect` 严格站内路径校验，防开放重定向。
- [ ] 回调参数、Token、密钥不进入日志、审计或前端响应。
- [ ] `disabled` 账户禁止 OAuth 登录并吊销历史会话。
- [ ] 解绑时检查最后一种登录方式。
- [ ] 发起、回调按 IP 限流，且不与密码 / 通行密钥账户锁定混用。
- [ ] 生产使用 HTTPS，Cookie `Secure` 开启，重定向 URI 与 Azure 注册完全一致。
- [x] 客户端密钥经 `MAIL_SETTINGS_KEY` 加密存入 `oauth_provider_settings`，接口只返回 `client_secret_set`，不进入日志、审计或前端响应；仍提醒管理员在 Azure 侧设置过期提醒。
- [x] 配置管理接口按 `oauth:settings:read` / `oauth:settings:write` 鉴权，写操作记录审计且不包含密钥。

## 10. 测试计划

后端单元 / 集成测试（尽量使用本地 mock OIDC 服务与测试数据库，不依赖真实微软）：

配置管理已覆盖单元测试：客户端 ID / 租户 / 允许租户 / 回调地址规范化与非法值拒绝、启用必填校验、`secret` 模块加解密往返与缺少密钥失败；待补充真实 PostgreSQL 集成测试验证权限、审计与密钥不回显。

- state 生成、过期、重复使用、Cookie 不匹配拒绝。
- PKCE verifier / challenge 校验与错误 verifier 拒绝。
- `redirect` 清洗：拒绝 `//evil.com`、绝对 URL、反斜杠、控制字符与 `/api/` 路径。
- ID Token 校验：错误签名、未知 `kid`、错误 `aud`、错误 `iss`、错误 `tid`、过期 / 未生效、错误 `nonce`、非 RS256 算法均拒绝。
- 租户策略：`common`、`consumers`、`organizations`、指定租户、允许租户白名单的个人账户与组织账户组合。
- 登录流程：首次自动注册、已绑定登录、禁用账户拒绝并吊销会话、已有邮箱冲突不自动合并、无邮箱失败。
- 并发首次登录同一微软身份与邮箱唯一约束冲突处理。
- 绑定：已登录绑定、重复绑定、跨用户占用、会话用户与 state 不一致。
- 解绑：成功解绑、不存在身份、解绑最后一种登录方式返回 `409`。
- 认证回归：现有密码登录、通行密钥、会话吊销、权限与审计测试不回归。
- 前端：`vue-tsc` / `npm run build` 通过；开发模式用个人微软账户与工作 / 学校账户各手工验证一次登录、绑定与解绑。

## 11. 文档与部署同步

已完成（配置管理）：

- `server/.env.example`、`deploy/.env.example`、`deploy/.env.local.example` 补充 `MAIL_SETTINGS_KEY` 用于加密 OAuth 客户端密钥的说明，不再增加 `MICROSOFT_*` 环境变量。
- `README.md`、`docs/auth-bff.md`、`docs/architecture.md` 已同步控制台第三方登录配置、权限、审计、数据表与共享加密模块说明。

实现登录流程时继续更新：

- 同步本文状态与第 5、6、7 节，记录实际实现差异；部署文档补充 Azure 回调地址与 HTTPS 要求。
- 前端登录页、账户页与 `api.ts` 文档说明；`docs/architecture.md` 补充 `oauth/` 模块与 `0009` 迁移。

## 12. 实施顺序

1. [已完成] 控制台第三方登录配置页、`0008_oauth_settings.sql`、`oauth_provider_settings`、配置管理接口、权限与审计。
2. 完成 Azure 应用注册，并在控制台填写本地 / 生产回调 URI 与客户端参数。
3. 新增 `0009_oauth_identities.sql` 迁移与 `repo::oauth` 身份读写。
4. 实现 OAuth state 存储、微软 OIDC 客户端（authorize URL / Token 交换 / ID Token 与 JWKS 校验），配置从 `oauth_provider_settings` 读取。
5. 实现 `/api/auth/providers`、`start`、`callback`、`link/start`、`identities` 与解绑接口，接入会话、限流与审计。
6. 确定并实现无密码账户的初始密码 / 注销兼容方案。
7. 前端登录页接入真实微软跳转与错误提示；账户页增加第三方登录绑定管理。
8. 补充测试、联调个人与组织账户，执行 `cargo test`、`npm run build`，更新文档并提交 `develop`。

## 13. 验收标准

- 已可在控制台「第三方登录」配置 Microsoft 参数；客户端密钥加密保存、只返回是否已设置且不回显。
- 未配置微软凭据时，登录页不显示可点击的微软入口，直接访问 OAuth 路由得到明确错误提示。
- 配置完成后，个人 Microsoft 账户与工作 / 学校账户均可在允许的租户策略下完成登录。
- 首次登录自动创建无密码普通用户；已有本地邮箱不自动合并。
- 已登录用户可绑定 / 解绑微软账户，且不能解绑最后一种登录方式。
- 禁用账户无法通过微软登录，审计记录完整且不包含 Token / 密钥。
- 不引入前端 Token 存储，现有密码、通行密钥、会话管理与 RBAC 回归通过。

## 14. 待确认事项

以下采用推荐默认值即可开工，如需调整请在实现前确认：

1. **允许租户默认范围**：默认 `common`（个人 + 组织账户），是否首期只允许个人账户（`consumers`）？
2. **邮箱来源**：是否申请 `User.Read` 并通过 Graph `/me` 兜底补全邮箱，还是仅使用 ID Token 的 `email`、缺失即失败以减少权限面？
3. **无密码账户兼容**：是否在首期加入“设置初始密码”接口，以便微软自动注册用户可修改密码 / 注销账户？
4. **客户端凭据**：首期使用 Client Secret 还是直接使用证书？
