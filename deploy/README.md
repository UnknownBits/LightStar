# 生产部署（Docker Compose + Caddy）

两个容器：`app`（应用镜像）与 `caddy`（反向代理 + 自动 HTTPS）。
数据库与 Redis 是外部依赖，需要你自己提供连接串。

```
外网 ──443──▶ caddy ──内网 app:8080──▶ lightstar-app
                │
                └─ 自动申请/续期证书，证书存于 caddy_data 卷
```

## 前置条件

- 一台有公网 IP 的服务器，已安装 Docker 与 Compose 插件
- 一个域名，A/AAAA 记录已指向该服务器
- 防火墙放行 **80** 与 **443**（80 用于 ACME 校验与跳转）
- PostgreSQL 已就绪；Redis 建议也预先就绪（或启用下方 `with-redis`）

## 首次部署

```bash
cd deploy
cp .env.example .env
vi .env          # 至少填 DOMAIN、DATABASE_URL，以及 RP_ID / RP_ORIGIN

docker compose pull
docker compose up -d
```

检查：

```bash
docker compose ps                        # app 应为 healthy
curl -fsS "https://$(grep '^DOMAIN=' .env | cut -d= -f2)/api/health"
docker compose logs -f caddy             # 首次启动会看到 ACME 签发日志
```

## 本地 Docker 完整部署（不依赖公网域名）

用于在本机一次性启动完整栈：`Caddy → app → PostgreSQL + Redis`，不申请 TLS 证书，只监听 `127.0.0.1`。

```bash
# 在仓库根目录执行
cp deploy/.env.local.example deploy/.env.local
# 编辑 deploy/.env.local，填写 POSTGRES_PASSWORD、REDIS_PASSWORD、MAIL_SETTINGS_KEY

docker compose --env-file deploy/.env.local -f deploy/docker-compose.local.yml up -d --build
docker compose --env-file deploy/.env.local -f deploy/docker-compose.local.yml ps
curl -fsS http://localhost:8080/api/health
```

- 访问地址：`http://localhost:8080`（`localhost` 属于安全上下文，通行密钥可直接使用）。
- 首次启动会创建 `SUPER_EMAIL` 对应的 super 账户，初始密码只打印一次到 app 日志：
  ```bash
  docker compose --env-file deploy/.env.local -f deploy/docker-compose.local.yml logs app
  ```
  保存后立即登录修改；忘记时执行 `... exec app lightstar-server reset-password`。
- 该模式使用 HTTP 与 `COOKIE_SECURE=false`，仅适用于本机开发/验收，不要暴露到公网。
- 本地 PostgreSQL 映射到 `127.0.0.1:${POSTGRES_PORT:-5432}`，可用 `localhost:5432`、库 `lightstar`、用户 `lightstar_app` 连接（密码见 `deploy/.env.local` 中的 `POSTGRES_PASSWORD`）。
- 本地 Redis 映射到 `127.0.0.1:${REDIS_PORT:-6379}`，可用 `localhost:6379` 连接（密码见 `deploy/.env.local` 中的 `REDIS_PASSWORD`）。
- 停止：`docker compose --env-file deploy/.env.local -f deploy/docker-compose.local.yml down`
- 彻底清空本地数据：在上述命令末尾加 `-v`（会删除 PostgreSQL、Redis 与 Caddy 数据卷）。

## 日常更新 / 回滚

```bash
# 更新到 master 最新
docker compose pull && docker compose up -d

# 回滚到某次构建（镜像标签即提交短 SHA）
LIGHTSTAR_IMAGE=ghcr.io/unknownbits/lightstar:sha-abc1234 \
  docker compose up -d
```

数据库迁移在应用启动时自动执行，不需要单独步骤。

## 没有独立 Redis 时

```bash
# 在 .env 中加上 REDIS_PASSWORD=强随机值，并把 REDIS_URL 设为：
#   redis://:强随机值@redis:6379
docker compose --profile with-redis up -d
```

Redis 数据存放在 `redis_data` 卷，重启不丢登录态。

## 注意事项

- **镜像默认私有**。若 GHCR 包未设为 public，需要先登录：
  ```bash
  echo "$GH_TOKEN" | docker login ghcr.io -u <用户名> --password-stdin
  ```
- **`RP_ID` / `RP_ORIGIN` 写错会导致通行密钥无法注册或登录**。规则：`RP_ID` 是不带协议和端口的域名，`RP_ORIGIN` 是完整来源（`https://域名`），二者必须匹配；改了域名要同步修改，且旧通行密钥会失效。
- **`COOKIE_SECURE=true` 是必须的**。经 Caddy 之后所有流量都是 HTTPS，关闭它会让会话 Cookie 在明文链路传输。
- **`app` 不发布宿主机端口**，只能经 Caddy 访问。需要本地调试时可临时 `docker compose exec app` 或改 `expose` 为 `ports`（不建议长期开启）。
- Caddy 的证书在 `caddy_data` 卷里，**不要删这个卷**，否则会触发 Let's Encrypt 的签发频率限制。
- 应用容器无状态，可任意重建；业务数据都在外部 PostgreSQL。
