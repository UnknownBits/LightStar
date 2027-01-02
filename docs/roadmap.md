# 下一步路线

按“先能上线、再补安全、最后做体验”的顺序推进。状态以仓库实际代码为准。

## P0：上线阻塞

- [x] 推送 `develop` 到远端（邮箱验证、RBAC、代码结构整理）。
- [ ] 生产部署：DNS、GHCR 镜像、`deploy/docker-compose.yml`、Caddy TLS。
- [ ] 生产环境变量：`SUPER_EMAIL`、`MAIL_SETTINGS_KEY`、`COOKIE_SECURE=true`、`RP_ID` / `RP_ORIGIN` 换成真实域名。
- [ ] Resend 发件域名完成 SPF / DKIM / DMARC 验证，测试邮件真实投递。
- [ ] 首次启动后确认 super 账户，保存初始密码并立即改密。
- [x] 帖子系统一期：板块、帖子 CRUD、扁平评论、版主管理、Markdown 服务端渲染与清洗、内容限流、审计、前端页面与控制台面板（详见 [`posts.md`](./posts.md)）。

## P1：安全与稳定性

- [ ] 删除最后一枚通行密钥的 TOCTOU：把“检查数量 + 删除”收进事务，或依赖数据库约束（注册凭证的 check-then-insert 竞态已由 `ON CONFLICT DO NOTHING` 修复）。
- [x] 登录限流：按 IP 与账户双维度，失败计数放 Redis（未配置时内存），带冷却与退避。
- [x] 优雅退出：`axum::serve(...).with_graceful_shutdown(...)`，停止接收新请求并等待在途请求。
- [x] 账户状态变更审计：`disabled` / `active` / `unverified` 变化写入 `audit_logs`（`0005` 触发器，含直接 SQL 变更）。
- [x] WebAuthn 算法矩阵、安全审查与审计：补齐 EdDSA（Ed25519），仅接受 `attestation=none`；完成注册公钥结构 / 空凭证 ID、`crossOrigin` / `topOrigin`、发现式登录与 `userHandle`、通行密钥登录失败限流、注册 `ON CONFLICT` 竞态加固，并完成 `webauthn-rs 0.6.3` 迁移评估（见 [`webauthn.md`](./webauthn.md)）。
- [x] 清理测试残留账户（`verify-test-*`、`verify-flow-*`、`verify-edge-*`、`status-test-*`、`auth-test-*`、`repo-test-*`；保留用户确认的两个示例账户）。
- [ ] CI：`cargo fmt --check`、`cargo test`、`cargo clippy -D warnings`、前端 `npm run build`。

## P2：功能与体验

- [ ] 帖子系统二期：点赞/收藏/举报、图片上传、楼中楼、搜索、草稿/定时发布、热榜、通知。
- [x] 关注与好友系统：单向关注与关注动态流、互关/直接申请好友（同意默认互关）、黑名单与前端入口（方案见 [`friends.md`](./friends.md)）。
- [x] 控制台权限管理界面：用户列表「修改」按钮打开右侧抽屉，可编辑角色与个人 allow/deny 覆盖（后端 `/api/permissions` 已就绪）。
- [ ] 邮件密钥“清除”操作：当前留空表示不修改，清除需要显式按钮（接口传空字符串）。
- [x] 控制台第三方登录配置页：Microsoft OAuth 参数配置、客户端密钥加密保存与只写不回显、权限与审计（登录流程待实现，方案见 [`microsoft-oauth.md`](./microsoft-oauth.md)）。
- [ ] 继续拆分大页面：`AccountView.vue`（资料 / 密码 / 通行密钥 / 外观）可拆成独立面板。
- [ ] `api.ts` 按领域拆分（auth / users / mail / permissions），保留统一 request 封装。
- [x] 审计日志查询界面（只读，按事件与用户筛选；`GET /api/admin/audit-logs` 需要 `audit:read`）。
- [x] 控制台概览仪表盘：仿 Apex Dashboard 核心组件（带迷你趋势图的统计卡片、ECharts 折线/环形图、目标进度、近期用户与动态），数据来自现有 `/api/users` 与 `/api/admin/audit-logs`。
- [ ] 生产监控：健康检查、错误日志、数据库连接池与 Redis 指标。

## 已知限制

- 通行密钥依赖 `RP_ID` / `RP_ORIGIN`，生产必须使用 HTTPS 且与访问域名一致。
- 通行密钥为自研 WebAuthn 校验（ES256 / RS256 / EdDSA），仅接受 `attestation = none`，不做证书链信任校验；迁移评估见 [`webauthn.md`](./webauthn.md)。
- 未配置 `MAIL_SETTINGS_KEY` 时无法在控制台保存邮件密钥或第三方登录客户端密钥；更换该密钥会导致已存密钥无法解密。
- 第三方登录目前仅提供控制台配置管理，微软登录、回调与账户绑定尚未实现（见 [`microsoft-oauth.md`](./microsoft-oauth.md)）。
- 会话默认存进程内存；多实例或重启不掉线必须配置 `REDIS_URL`。
