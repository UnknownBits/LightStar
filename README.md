# LightStar 社区

[![Docker 生产镜像](https://github.com/UnknownBits/LightStar/actions/workflows/docker-publish.yml/badge.svg)](https://github.com/UnknownBits/LightStar/actions/workflows/docker-publish.yml)

LightStar 社区是面向 LightStar Server 的社区站点，采用前后端一体的仓库结构：前端为 Vue 3 + TypeScript + Vite，后端为 Rust + Axum + PostgreSQL，并可通过 Docker + Caddy 部署到生产环境。

## 功能特性

- **账户与登录**：邮箱注册与验证码校验、密码登录、HttpOnly Cookie 会话、登录失败限流、登录设备管理、个人资料维护与账户注销。
- **通行密钥（WebAuthn）**：支持 ES256 / RS256 / EdDSA（Ed25519）与条件登录 UI；可在账户页添加或删除通行密钥，已接入登录失败限流与安全审计。
- **社区内容**：板块、Markdown 帖子与扁平评论；支持置顶、精华、评论锁、隐藏、恢复与删除等版主操作；游客可浏览，Markdown 由服务端渲染并清洗。
- **关注与好友**：支持单向关注与「关注」动态流；互相关注后可申请好友，直接申请好友被同意后自动互相关注；提供好友申请、好友 / 粉丝 / 关注列表、黑名单（禁用账户可被拉黑但无法操作）、好友申请隐私开关与主页关系操作。
- **权限与后台**：四级角色（`user` / `moderator` / `admin` / `super`）与权限目录，支持个人 allow / deny 覆盖；控制台提供概览仪表盘、邮件设置、第三方登录配置、帖子与板块管理、审计日志查询。
- **邮件服务**：支持 SMTP 与通用 HTTP API（可对接 Resend、DirectMail、腾讯云 SES 等服务），可在控制台配置并发送测试邮件；邮箱密码 / API Key 使用 `MAIL_SETTINGS_KEY` 加密保存。
- **第三方登录配置**：控制台可维护 Microsoft（Entra ID / 个人 Microsoft 账户）OAuth 客户端 ID、加密保存的客户端密钥、租户范围、回调地址与允许租户白名单；密钥只写不回显，当前仅提供配置管理，微软登录流程尚未实现。
- **存储与运维**：PostgreSQL 启动时自动迁移；Redis 可选，用于会话、WebAuthn 挑战与限流计数共享；支持优雅退出、Docker 多架构生产镜像与本地完整 Docker 栈。
- **统一 UI 组件**：`front/src/components/ui/` 提供 `U*` 通用组件（按钮、表单、弹窗、抽屉、表格、图表等）；开发模式下的 `/example` 页面展示组件用法，生产构建不包含该页面。

## 技术栈

| 层 | 技术 |
| --- | --- |
| 前端 | Vue 3、TypeScript、Vite 7、Pinia、Vue Router、ECharts |
| 后端 | Rust、Axum 0.8、Tokio、sqlx 0.9、Argon2、自研 WebAuthn 校验 |
| 存储 | PostgreSQL（业务数据与审计日志）；Redis（可选，会话 / WebAuthn 挑战 / 限流） |
| 邮件 | SMTP（`lettre`）或 HTTP API，密钥加密存库 |
| 部署 | Docker 多阶段构建、Docker Compose、Caddy 自动 HTTPS、GitHub Actions + GHCR |

## 项目结构

```text
.
├── front/          Vue 3 前端（页面、组件、状态、路由）
├── server/         Rust / Axum 后端（API、repo 层、迁移、测试）
├── deploy/         生产与本地 Docker Compose、Caddy 配置及部署说明
├── docs/           架构、认证、WebAuthn、帖子系统与路线图文档
├── Dockerfile      生产镜像构建
└── .github/        GHCR 多架构镜像发布工作流
```

## 快速开始

### 方式一：Docker 本地完整栈（一键体验）

在仓库根目录执行：

```bash
cp deploy/.env.local.example deploy/.env.local
# 编辑 deploy/.env.local，填写 POSTGRES_PASSWORD、REDIS_PASSWORD、MAIL_SETTINGS_KEY 等

docker compose --env-file deploy/.env.local -f deploy/docker-compose.local.yml up -d --build
docker compose --env-file deploy/.env.local -f deploy/docker-compose.local.yml ps
```

启动后访问 `http://localhost:8080`。首次启动会创建 `SUPER_EMAIL` 对应的 `super` 账户，初始密码只打印一次到应用日志：

```bash
docker compose --env-file deploy/.env.local -f deploy/docker-compose.local.yml logs app
```

忘记密码可执行：

```bash
docker compose --env-file deploy/.env.local -f deploy/docker-compose.local.yml exec app lightstar-server reset-password
```

该模式包含 `Caddy → app → PostgreSQL + Redis`，使用 HTTP 与 `COOKIE_SECURE=false`，仅适合本机开发 / 验收，不要暴露到公网。PostgreSQL 与 Redis 仅映射到 `127.0.0.1`（默认 `5432` / `6379`，可通过 `POSTGRES_PORT` / `REDIS_PORT` 调整），更多说明见 [`deploy/README.md`](deploy/README.md)。

### 方式二：本地开发模式

前置要求：Rust stable、Node.js 22+、PostgreSQL；Redis 6.2+ 为可选项。

1. 创建数据库：

   ```sql
   CREATE ROLE lightstar_app LOGIN PASSWORD 'change-me';
   CREATE DATABASE lightstar OWNER lightstar_app;
   ```

2. 启动后端：

   ```bash
   cd server
   cp .env.example .env
   # 编辑 .env：至少填写 DATABASE_URL，并按需配置 RP_ID、RP_ORIGIN、SUPER_EMAIL 等
   cargo run
   ```

   服务默认监听 `http://127.0.0.1:8080`，可通过 `GET /api/health` 检查。启动时会自动执行 `server/migrations/` 下的迁移；未配置邮件服务时，邮箱验证码会写入服务端日志。

3. 启动前端：

   ```bash
   cd front
   npm install
   npm run dev
   ```

   访问 `http://localhost:5173`。Vite 已将 `/api` 代理到 `http://127.0.0.1:8080`；开发模式额外注册 `/example` 组件示例页。

4. 可选：启用 Redis。在 `server/.env` 中设置：

   ```bash
   REDIS_URL=redis://127.0.0.1:6379
   ```

   未配置 Redis 时会话、WebAuthn 挑战、登录限流和内容写入限流保存在进程内存中，适合单实例开发，重启会清空登录态与计数；生产或多实例部署建议配置 Redis。Redis 连接失败时服务会拒绝启动。使用密码或 TLS 时写法如 `rediss://:password@host:6379`。

## 配置说明

常用后端环境变量（完整模板见 [`server/.env.example`](server/.env.example)）：

| 变量 | 说明 |
| --- | --- |
| `DATABASE_URL` | 必填，PostgreSQL 连接串；生产环境建议启用 TLS |
| `HOST` / `PORT` | 监听地址与端口，默认 `127.0.0.1:8080` |
| `DIST_DIR` | 前端生产构建目录，默认 `../front/dist` |
| `RP_ID` / `RP_ORIGIN` | WebAuthn 的 RP ID 与页面来源，必须与实际访问域名一致 |
| `RP_NAME` / `EXTRA_ORIGINS` | 通行密钥展示名称与额外允许的页面来源（逗号分隔） |
| `COOKIE_SECURE` | 生产 HTTPS 部署必须设为 `true` |
| `REDIS_URL` | 可选，会话 / 挑战 / 限流共享存储 |
| `SUPER_EMAIL` | 系统尚无 `super` 账户时，首次启动创建根账户使用的邮箱 |
| `MAIL_SETTINGS_KEY` | 32 字节 base64 密钥，用于加密控制台中保存的邮箱密码 / API Key 与第三方登录客户端密钥；可用 `openssl rand -base64 32` 生成 |

其他模板：本地 Docker 使用 [`deploy/.env.local.example`](deploy/.env.local.example)，生产 Compose 使用 [`deploy/.env.example`](deploy/.env.example)。

## 部署

### 生产部署

生产环境推荐使用 Docker Compose + Caddy：

```bash
cd deploy
cp .env.example .env
# 编辑 .env：填写 DOMAIN、DATABASE_URL、REDIS_URL、RP_ID / RP_ORIGIN 等
docker compose pull
docker compose up -d
```

完整步骤、`with-redis` 配置档、镜像登录与回滚方式见 [`deploy/README.md`](deploy/README.md)。手动部署与 Docker 部署指南也发布在 GitHub Wiki：

- [Wiki 首页](https://github.com/UnknownBits/LightStar/wiki)
- [手动部署指南](https://github.com/UnknownBits/LightStar/wiki/Manual-Deployment)
- [Docker 部署指南](https://github.com/UnknownBits/LightStar/wiki/Docker-Deployment)

日常开发在 `develop` 分支进行；推送到 `master` 会触发 `.github/workflows/docker-publish.yml` 的质量检查，并构建 `amd64` / `arm64` 多架构镜像 `ghcr.io/unknownbits/lightstar:latest`（同时提供 `sha-<短提交>` 标签）。

生产环境请确认：

- WebAuthn 依赖安全上下文，生产必须使用 HTTPS，且 `RP_ID`、`RP_ORIGIN` 与实际域名严格匹配；`COOKIE_SECURE=true`。
- 为 PostgreSQL、Redis 使用强随机密码；`.env`、`.env.local` 已被忽略，切勿提交或泄露。
- 保存首次启动打印的初始 `super` 账户密码并立即修改；修改 `MAIL_SETTINGS_KEY` 会导致已加密保存的邮件密钥与第三方登录客户端密钥无法解密。
- 生产 `app` 容器不直接暴露端口，只通过 Caddy 访问；不要删除 Caddy 数据卷，否则会重新签发证书。

## 测试与构建

```bash
# 后端（在 server/ 目录）
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test

# 前端（在 front/ 目录）
npm run type-check
npm run build
```

前端目前暂无单元测试文件；后续添加用例后可执行 `npm run test:unit -- --run`。

后端部分集成测试需要显式指定测试环境；未设置时相关用例会自动跳过：

```bash
# PostgreSQL 集成测试（会创建临时用户并在结束时清理）
LIGHTSTAR_TEST_DATABASE_URL=postgres://user:pass@127.0.0.1:5432/lightstar cargo test

# Redis 集成测试
LIGHTSTAR_TEST_REDIS_URL=redis://127.0.0.1:6379 cargo test redis_
```

## 文档

| 文档 | 内容 |
| --- | --- |
| [架构说明](docs/architecture.md) | 目录分层、请求生命周期、数据表与模块边界 |
| [认证与授权](docs/auth-bff.md) | 会话、邮箱验证、通行密钥、RBAC 与审计 |
| [微软 OAuth 接入方案](docs/microsoft-oauth.md) | Microsoft Entra ID / OIDC 登录、账户绑定、控制台配置与安全设计（配置管理已实现，登录流程待实现） |
| [WebAuthn 实现与安全审计](docs/webauthn.md) | 算法兼容矩阵、校验流程、attestation 策略与迁移评估 |
| [帖子系统](docs/posts.md) | 板块、帖子、评论、版主管理、内容安全与限流 |
| [关注与好友系统](docs/friends.md) | 单向关注追踪动态、互关与好友申请、直接申请自动互关、黑名单与隐私设置 |
| [下一步路线](docs/roadmap.md) | 上线阻塞、安全加固与后续功能计划 |
| [部署说明](deploy/README.md) | 生产 Docker Compose / Caddy 与本地 Docker 栈 |

---

<p align="center">
  <a href="https://www.jetbrains.com/webstorm/">
    <img src="https://resources.jetbrains.com.cn/storage/products/company/brand/logos/WebStorm.png" alt="WebStorm" width="220" />
  </a>
</p>
<p align="center">
  本项目使用 <a href="https://www.jetbrains.com/webstorm/">JetBrains WebStorm</a> 开发。
</p>
