# LightStar 社区

## 文档

- [架构说明](docs/architecture.md)：目录分层、请求生命周期、数据表
- [认证与授权](docs/auth-bff.md)：会话、邮箱验证、通行密钥、RBAC
- [WebAuthn 实现与安全审计](docs/webauthn.md)：算法兼容矩阵、attestation 策略、`webauthn-rs` 迁移评估
- [帖子系统](docs/posts.md)：板块、帖子、评论、版主管理、内容安全与限流
- [下一步路线](docs/roadmap.md)：上线阻塞、安全加固、功能计划

## 本地开发

### 后端（Rust / Axum）

```bash
cd server
cp .env.example .env      # 填写 DATABASE_URL（PostgreSQL 连接串）
cargo run                 # http://127.0.0.1:8080/api/health
```

用户、通行密钥与笔记都保存在 PostgreSQL 中，后端通过 `sqlx` 直连，启动时自动执行 `server/migrations/` 下的迁移。连接串只保存在服务端的 `server/.env`（已被 `.gitignore` 排除），前端不接触任何数据库信息。

用户 ID 使用原生 `UUID`，邮箱以小写形式存储（数据库有 `CHECK (email = lower(email))` 约束和 `lower(email)` 唯一索引兜底，应用层的注册 / 登录 / 改邮箱也会统一转小写）。

建库示例（在目标 PostgreSQL 中执行，密码自行替换）：

```sql
CREATE ROLE lightstar_app LOGIN PASSWORD 'change-me';
CREATE DATABASE lightstar OWNER lightstar_app;
```

对应的 `DATABASE_URL` 形如 `postgres://lightstar_app:change-me@127.0.0.1:5432/lightstar?sslmode=disable`；生产环境请按实际开启 TLS（如 `sslmode=require`）。

### 前端（Vue 3 / Vite）

```bash
cd front
npm install
npm run dev               # http://localhost:5173
```

Vite 已将 `/api` 代理到 `http://127.0.0.1:8080`。登录、注册与通行密钥（WebAuthn）均通过 `/api/*` 调用后端。

### Redis（会话、WebAuthn 挑战、登录限流与内容限流存储，建议）

默认会话、WebAuthn 挑战、登录失败计数与帖子/评论写入限流计数都保存在后端进程内存中，单实例可用，但重启会清空登录态、进行中的登录流程与限流计数。配置 Redis 后，它们都可跨实例共享：会话重启不掉线，多实例部署也不需要粘性会话。

在 `server/.env` 中加入：

```bash
REDIS_URL=redis://127.0.0.1:6379
```

Windows 本地可用 Memurai 或 Redis for Windows，默认端口 6379；生产环境支持 `rediss://` 与密码，例如 `rediss://:password@host:6379`。Redis 需 6.2+（WebAuthn 挑战使用 `GETDEL` 一次性消费）。留空则回退到内存存储，启动日志会明确提示。Redis 连接失败时服务会拒绝启动，避免误以为多实例共享已生效。

运行 Redis 集成测试（使用独立测试库更稳妥）：

```bash
LIGHTSTAR_TEST_REDIS_URL=redis://127.0.0.1:6379 cargo test redis_
```

### WebAuthn

- 本地 `localhost` 属于安全上下文，可直接调起指纹 / 面容 / PIN；生产环境必须使用 HTTPS。
- `RP_ID`、`RP_ORIGIN`、`EXTRA_ORIGINS` 在 `server/.env` 中配置，需与实际访问域名一致。
- 注册后用邮箱登录，进入「账户」页添加通行密钥，之后可在登录页选择「使用通行密钥登录」。
- 支持 ES256、RS256 与 EdDSA（Ed25519）；注册选项会同时公布三种算法，Ed25519 使用 `verify_strict` 验签。
- 仅接受 `attestation = none`（`fmt = none` 且 `attStmt` 为空），不校验证书链或 FIDO MDS，`aaguid` 只作信息记录。
- 挑战 5 分钟内有效且只能消费一次；未配置 Redis 时存单实例内存，配置后自动跨实例共享。
- 登录 `begin` 统一返回发现式选项（不按邮箱查询或泄露该账户的凭证列表）；断言必须携带与凭证所属用户一致的 `userHandle`。注册阶段会完整校验 COSE 公钥结构并拒绝空凭证 ID；`clientDataJSON.crossOrigin=true` 或非法 `topOrigin` 一律拒绝。
- 通行密钥登录失败接入 `LoginLimiter`（IP + 用户维度），连续失败返回 429 与 `Retry-After`；成功只清账户维度，保留 IP 维度。
- 服务端强制校验认证器数据中的 UV 标志：认证器必须支持 PIN、指纹或面容等用户验证。
- 算法兼容矩阵、校验流程、安全审计结论与 `webauthn-rs 0.6.3` 迁移评估见 [`docs/webauthn.md`](docs/webauthn.md)。

### 通行密钥存储与审计

- `user_passkeys.public_key` 保存 COSE_Key 原始字节（`BYTEA`），算法单独存 `alg` 列（`-7` = ES256、`-257` = RS256、`-8` = EdDSA/Ed25519）。验签时会比对两处算法，不一致直接失败，避免数据错位导致验签用错算法。
- `aaguid`、`backup_eligible`、`backup_state` 记录认证器型号与备份状态；`backup_state` 在每次登录时刷新，反映凭证是否已被同步到云端。
- 安全事件写入 `audit_logs`（`actor_id` / `event` / `target_id` / `detail`）。目前覆盖 `passkey_registered`、`passkey_deleted`、`passkey_counter_regression`、RBAC 授权变更、`email_verified`、`email_changed`，以及由数据库触发器记录的 `account_status_changed`（含直接 SQL 修改，此时 `actor_id` 为空、`detail.source` 为 `database`）。
- 审计是旁路能力：写入失败只记录错误日志，不会回滚已经成功的业务操作；状态变更触发器内部也会吞掉审计异常并发出 `WARNING`。

运行 PostgreSQL 集成测试（会创建临时用户并在结束时删除，需显式指定库地址）：

```bash
LIGHTSTAR_TEST_DATABASE_URL=postgres://user:pass@127.0.0.1:5432/lightstar cargo test
```

帖子系统测试会临时创建用户、帖子与板块并在结束时清理；未设置 `LIGHTSTAR_TEST_DATABASE_URL` 时自动跳过真实数据库测试。帖子相关的权限、状态机、接口与内容安全说明见 [`docs/posts.md`](docs/posts.md)。
