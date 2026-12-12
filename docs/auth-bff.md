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
  │                                            │ 内存 SessionStore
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

## 代码位置

| 文件 | 职责 |
| --- | --- |
| `server/src/session.rs` | `SessionStore`：创建 / 命中续期 / 吊销，含单元测试 |
| `server/src/auth.rs` | 密码哈希、Cookie 读写、`AuthUser` 提取器 |
| `server/src/api.rs` | 登录、登出、改资料时的会话生命周期 |
| `server/src/main.rs` | `csrf_guard` 中间件、来源白名单 |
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

## 部署注意

会话存在进程内存里，因此：

- **单实例**：开箱可用。
- **多实例 / 重启不掉线**：把 `SessionStore` 换成 DB 或 Redis 实现即可，
  `create / touch / list_for_user / revoke / revoke_owned / revoke_user` 方法签名保持不变，
  调用方（`api.rs`、`auth.rs`）不需要改动。
