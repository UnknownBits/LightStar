# LightStar 社区

## 本地开发

### 后端（Rust / Axum）

```bash
cd server
cp .env.example .env      # 填写 WB_ENDPOINT / WB_KEY / JWT_SECRET
cargo run                 # http://127.0.0.1:8080/api/health
```

凭据只保存在服务端的 `server/.env`（已被 `.gitignore` 排除），前端不得直连云数据库。

### 前端（Vue 3 / Vite）

```bash
cd front
npm install
npm run dev               # http://localhost:5173
```

Vite 已将 `/api` 代理到 `http://127.0.0.1:8080`。登录、注册与通行密钥（WebAuthn）均通过 `/api/*` 调用后端。

### WebAuthn

- 本地 `localhost` 属于安全上下文，可直接调起指纹 / 面容 / PIN；生产环境必须使用 HTTPS。
- `RP_ID`、`RP_ORIGIN`、`EXTRA_ORIGINS` 在 `server/.env` 中配置，需与实际访问域名一致。
- 注册后用邮箱登录，进入「账户」页添加通行密钥，之后可在登录页选择「使用通行密钥登录」。
