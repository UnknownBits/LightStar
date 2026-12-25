# WebAuthn（通行密钥）实现说明与安全审计

本文对应以下代码，记录当前实现的算法兼容矩阵、校验流程、attestation 策略、`webauthn-rs` 迁移评估与安全审计结论。修改通行密钥逻辑时请同步更新本文。

- `server/src/passkey.rs`：协议报文解析与签名校验（纯 Rust，不依赖 OpenSSL）
- `server/src/api/passkeys.rs`：注册 / 登录 / 凭证管理接口
- `server/src/flow.rs`：一次性挑战存储（内存 / Redis）
- `server/src/config.rs`、`server/src/main.rs`：`RP_ID`、`RP_ORIGIN`、`EXTRA_ORIGINS`

## 结论摘要

- 支持 **ES256**、**RS256**、**EdDSA（Ed25519）**；注册选项 `pubKeyCredParams` 同时公布三种算法（`-7`、`-257`、`-8`）。
- 仅接受 `attestation = none`：`fmt` 必须为 `none` 且 `attStmt` 为空，**不校验证书链 / FIDO MDS 信任链**，`aaguid` 仅作为信息记录，不作为可信设备身份。
- 已评估 `webauthn-rs 0.6.3`：该版本同样不支持 Ed25519（`EDDSA` 未列入实际验签算法），且状态序列化与凭证存储模型和当前表结构差异较大。本轮选择保留自研实现，补齐 Ed25519 并完成边界加固与文档化；后续满足迁移触发条件时再评估替换。
- 审计结论：在「已登录用户自行注册凭证 + 每次登录强制 UP/UV + 服务端一次性挑战 + 严格来源与 rpIdHash 校验」的威胁模型下，当前实现可用于生产通行密钥登录；仍有自研协议栈维护成本、无 attestation 信任、同步凭证计数器不可靠等已知局限。本文为内部安全审计记录，不等同于第三方渗透测试或正式认证。

## 算法兼容矩阵

| 算法 | COSE `alg` | COSE 公钥结构 | 签名与哈希 | 注册选项公布 | 断言验签 | 说明 |
| --- | --- | --- | --- | --- | --- | --- |
| ES256 | `-7` | `kty=2`（EC2），`crv=1`（P-256），`x`/`y` 各 32 字节 | ECDSA P-256 + SHA-256，接受 DER 或 64 字节原始格式 | 是（首选） | 是 | 平台通行密钥（iCloud 钥匙串、Google 密码管理器、Windows Hello 等）与多数安全密钥的主流算法 |
| RS256 | `-257` | `kty=3`（RSA），`n` 2048–8192 位，`e` 为 ≥3 的奇数（≤8 字节） | RSASSA-PKCS1-v1_5 + SHA-256 | 是 | 是 | 部分 Windows Hello / TPM 认证器使用 |
| EdDSA（Ed25519） | `-8` | `kty=1`（OKP），`crv=6`（Ed25519），`x` 32 字节 | Ed25519 PureEdDSA，64 字节签名；使用 `verify_strict` | 是 | 是 | 覆盖支持 Ed25519 的硬件安全密钥 / 软件认证器；主流平台通行密钥仍以 ES256 为主 |
| ES384 / ES512 | `-35` / `-36` | EC2 P-384 / P-521 | ECDSA + SHA-384/512 | 否 | 否 | 注册选项不公布；若认证器强行返回则拒绝 |
| RS384 / RS512 / PS256 等 | `-258` / `-259` / `-37` 等 | RSA | 其它 RSA 方案 | 否 | 否 | 注册选项不公布；若返回则拒绝 |
| Ed448 | `-8` + `crv=7` | OKP Ed448 | EdDSA | 否 | 否 | 算法标识相同但曲线不受支持，解析阶段拒绝 |

补充规则：

- 注册成功时把 COSE 公钥原始 CBOR 存入 `user_passkeys.public_key`（`BYTEA`），并把算法标识存入 `alg` 列。
- 每次断言验签前都要求 **COSE 公钥内声明的 `alg` 与数据库 `alg` 列一致**，不一致直接失败，避免数据错位导致用错算法。
- 符合规范的浏览器只会从 `pubKeyCredParams` 中选择算法；服务端仍对注册与登录响应做白名单校验，不信任客户端选择。
- 选中算法后必须同时满足对应公钥结构与签名格式要求，否则拒绝。

## 校验流程

### 注册（`/api/passkeys/register/*`）

1. `begin` 需要已登录会话（`AuthUser`），生成 32 字节 CSPRNG 挑战并存入 `FlowStore`（5 分钟 TTL，绑定 `user_id`），返回 `publicKey` 选项：`residentKey=required`、`userVerification=required`、`attestation=none`、公布 ES256/RS256/EdDSA。
2. `finish` 先原子消费挑战（失败也消耗，不能重放），校验流程类型与用户绑定。
3. 校验顶层凭证：`type == "public-key"`，`id` 为合法 base64url，`rawId`（若提供）解码后与 `id` 相同。
4. 校验 `clientDataJSON`：`type == "webauthn.create"`，`challenge` 与一次性挑战完全相等，`origin` 精确命中允许来源（`RP_ORIGIN` / `EXTRA_ORIGINS` 去掉尾斜杠后的字符串）。
5. 解析 `attestationObject`（CBOR）：`fmt` 必须为 `none`，`attStmt` 必须为空对象。
6. 校验 `authData`：长度 ≥ 37；`rpIdHash == SHA256(RP_ID)`；强制 `UP=1`、`UV=1`；要求 `AT=1` 并解析 `aaguid`、凭证 ID、COSE 公钥。
7. 校验顶层 `id` 解码后与 `authData` 内的凭证 ID 完全一致。
8. COSE 公钥算法必须在允许列表内；随后持久化凭证（同一 `credential_id` 已存在则拒绝）。

### 登录（`/api/passkeys/login/*`）

1. `begin` 可带邮箱（只返回该用户的 `allowCredentials`），也可不带邮箱走发现式登录（`allowCredentials` 为空）。挑战同样为 32 字节随机值、5 分钟一次性，`email` 分支绑定对应用户。
2. `finish` 消费挑战，按顶层 `id` 查找凭证；带邮箱的流程还要求凭证属于该用户。
3. 校验顶层凭证 `type` / `id` / `rawId` 自洽。
4. 校验 `clientDataJSON`：`type == "webauthn.get"`、`challenge`、`origin` 与注册一致。
5. 解析 `authenticatorData`：`rpIdHash == SHA256(RP_ID)`，强制 `UP=1`、`UV=1`。
6. 签名输入为 `authenticatorData || SHA256(clientDataJSON 原始字节)`；用数据库中的 COSE 公钥和 `alg` 验签。
7. 计数器策略（按注册时记录的 `backup_eligible` 分层）：
   - `backup_eligible = true`（可同步凭证）：计数停滞 / 回退只记审计，不阻断登录；恒为 0 视为正常。
   - `backup_eligible = false`（设备绑定凭证）：出现过正计数后新值不严格递增（含回到 0）视为克隆信号，先写审计再拒绝登录。
   - 历史数据 `backup_eligible = NULL`：仅在双方计数均非 0 时比较，异常时按非同步凭证阻断。
   - 计数器异常会先写入 `passkey_counter_regression` 审计（含策略与是否阻断），再决定是否返回错误。
8. 断言通过后才检查账户状态：`disabled` 账户拒绝登录并吊销全部会话；通过后更新 `sign_count`、`backup_state`、`last_login_at` 并建立会话。
9. 每次登录刷新 `backup_state`（BE 与 BS 同时为 1 才记为已备份）。

### 其它约束

- 数据库只保存公钥与元数据，不接触认证器私钥。
- 删除最后一枚通行密钥时，如果账户没有密码则拒绝，避免自锁；删除与注册审计写入失败只记日志不回滚业务（旁路审计）。
- `RP_ID`、`RP_ORIGIN` 必须与浏览器访问地址一致；生产环境必须 HTTPS。

## Attestation 策略

- 注册选项固定 `attestation: "none"`，服务端只接受 `fmt = "none"` 且 `attStmt` 为空。此前实现会忽略 `fmt`/`attStmt`，现改为明确拒绝其它格式，避免「服务端没校验却看起来像校验过」。
- 不做 X.509 证书链、FIDO Metadata Service（MDS）或自签名证明校验；因此 **`aaguid` 不代表经过验证的设备型号**，只用于展示/审计参考，不参与任何授权判断。
- 安全依据：通行密钥登录的安全性来自「注册发生在已登录会话中 + 登录时对一次性挑战的私钥签名验证」；attestation 证明的是认证器来源/认证等级，不阻止账户被钓鱼或会话被盗。对普通社区站点，`none` 是隐私友好且兼容性最好的默认值。
- 如果将来需要「仅允许认证过的设备型号 / 企业证明」：当前实现不满足，需要引入 attestation 格式解析、信任锚与吊销策略（届时可优先评估 `webauthn-rs` 或独立证明服务）。

## `webauthn-rs` 迁移评估

评估对象：`webauthn-rs` / `webauthn-rs-core` / `webauthn-rs-proto` **0.6.3**（crates.io，Rust 1.89+，MPL-2.0，纯 Rust，无 OpenSSL）。

| 维度 | 评估结果 |
| --- | --- |
| 算法覆盖 | `COSEAlgorithm::secure_algs()` 返回 ES384、RS256、ES256；`EDDSA` 被注释（标注测试未完成）。`COSEKey` 解析的 OKP 分支同样被注释，`crypto-glue 0.2.3` 不含 Ed25519 依赖。**迁移到 0.6.3 不能补齐 Ed25519**。 |
| 协议与安全能力 | 覆盖 attestation 解析（Packed、TPM、Android Key、Apple 等）与可配置信任锚，规范细节覆盖更完整；适合需要证明链或希望减少自研解析面的场景。 |
| 状态存储 | 注册/登录的 `PasskeyRegistration` / `PasskeyAuthentication` 状态需要服务端保存；序列化需开启 `danger-allow-state-serialisation` feature，意味着要替换当前 `FlowState { challenge }` 的 Redis 结构（可接受，挑战仅 5 分钟 TTL）。 |
| 凭证存储 | 使用序列化的 `Passkey` / `Credential` 结构（含 COSE 公钥、counter、backup 标志、attestation 状态等），与当前 `user_passkeys` 的原始 COSE + 独立列不同；需要兼容读取已有凭证或做数据迁移，否则存量通行密钥会失效。 |
| 计数器与审计 | 内置 `require_valid_counter_value` 是布尔开关，没有当前「同步凭证只记录、设备绑定凭证阻断」的分层策略；需基于返回的 `AuthenticationResult` 自行补审计/判定逻辑，可能改变现有安全策略与测试语义。 |
| 许可与依赖 | MPL-2.0（文件级 copyleft），依赖面包含 X.509 / attestation CA 等；当前依赖以 MIT / Apache-2.0 / BSD 为主。 |

**决定（本轮）**：不整体迁移。理由：

1. 0.6.3 不能解决本次指出的 Ed25519 缺口；
2. 存量凭证格式与挑战存储迁移风险高，而当前接口与计数器语义已稳定并有测试覆盖；
3. 通过直接引入 `ed25519-dalek 3`（BSD-3-Clause，纯 Rust）补齐 Ed25519，并补齐报文一致性/密钥边界/attestation 明确拒绝，可以更低风险地关闭当前缺口；
4. 已保留本文作为审计记录，后续若 `webauthn-rs` 支持 EdDSA，或产品需要 attestation 信任链/企业证明，或团队决定降低自研协议面维护成本，再按「存量凭证迁移 + 计数器策略回归测试」方案重新评估。

另观察到 `passkey-auth 0.3.2` 等较新的纯 Rust 库，但生态与审计积累不足，本轮不采用。

## 安全审计结论

### 已确认有效的控制

- 挑战：32 字节 `OsRng` 随机值、5 分钟 TTL、`GETDEL`/原子取出一次性消费；注册流程绑定用户，邮箱登录流程绑定用户。
- 来源校验：`clientDataJSON.type`、`challenge`、`origin` 精确校验；`rpIdHash` 与配置的 `RP_ID` 绑定；生产 HTTPS 作为部署前置条件。
- 用户验证：注册与登录都强制 `UP=1` 且 `UV=1`，不强制 UV 的认证器会被拒绝。
- 配方一致性：`alg` 列与 COSE 公钥内 `alg` 必须一致；注册选项不公布未支持算法。
- 账户保护：禁用账户的断言即使验签通过也不会创建会话；最后一枚凭证在无密码时不能删除。
- 审计：注册、删除、计数器异常写入 `audit_logs`；审计失败不阻断业务但记录错误日志。

### 本轮已修复 / 加固

| 问题 | 处理 |
| --- | --- |
| 不支持 Ed25519，部分支持 EdDSA 的认证器无法注册/登录 | 支持 `alg=-8`、OKP Ed25519 COSE 公钥与 64 字节签名，使用 `verify_strict`；注册选项公布 EdDSA；补充注册/断言/篡改/算法不匹配/缺 UV 测试 |
| 任意 `fmt` / `attStmt` 被静默忽略，可能被误解为已校验 attestation | 明确只接受 `fmt=none` 且 `attStmt` 为空；其它格式直接拒绝 |
| 未校验顶层 `id` / `rawId` / `type` 与 `authData` 凭证 ID 的一致性 | 注册要求顶层 `id` 解码后等于 `authData` 凭证 ID；注册与登录均校验 `type=public-key`、`id`/`rawId` 一致 |
| RSA 公钥未限制位数 / 指数 | 限制 2048–8192 位、指数为 ≥3 的奇数（≤8 字节）；并校验 `kty=3` |
| 文档未明确算法矩阵、attestation 边界与迁移评估 | 新增本文，并在 README / 架构文档中链接 |

### 残余风险与后续建议

1. **自研协议栈维护成本**：`passkey.rs` 仍包含手写 CBOR / authenticatorData 解析，长期看仍建议在条件成熟时迁移到经过更广泛审计的库；当前通过单元测试与明确拒绝未知输入控制风险。
2. **Attestation 不可信**：`aaguid` 与设备型号不可作为安全依据；若未来需要设备白名单或企业证明，必须引入信任链校验。
3. **同步凭证克隆检测有限**：同步到云端的多设备通行密钥计数器不可靠，服务端无法通过计数器检测其克隆；这是 WebAuthn 通行密钥的固有局限。建议对 `passkey_counter_regression` 审计配置告警，并关注异常 `blocked=true` 事件。
4. **设备绑定凭证的严格计数器策略**：计数器停滞/回退会被拒绝，可能误伤不维护计数器但声明 `backup_eligible=false` 的认证器；若线上出现此类兼容问题，需要评估是否调整策略并保留审计。
5. **登录接口未接入密码登录的失败限流**：`/api/passkeys/login/finish` 依赖签名不可伪造与一次性挑战，但未像密码登录那样接入 IP/账户失败计数，面对大量伪造断言请求时缺少应用层限流；建议后续补充或由网关层限流。
6. **WebAuthn 扩展/高级特性未使用**：未解析认证器扩展输出，也未支持企业证明、条件 UI 等；不影响当前通行密钥核心登录流程。
7. **配置依赖**：`RP_ID` / `RP_ORIGIN` / `EXTRA_ORIGINS` 配错会导致注册或登录全部失败；生产必须 HTTPS 且与访问域名严格一致。

### 测试覆盖

`server/src/passkey.rs` 的单元测试覆盖：

- ES256 注册与断言往返、挑战 / 来源 / rpId 不匹配、签名篡改；
- EdDSA（Ed25519）注册与断言往返、签名篡改、换密钥伪造、`alg` 不匹配、缺少 UV；
- 强制 UV（P-256 与 Ed25519）；
- `attestationObject` 非 `none` / 非空 `attStmt` 拒绝，顶层凭证 ID / rawId / type 不一致拒绝；
- 注册选项公布的算法与 `attestation=none`、`userVerification=required`；
- 算法白名单（如 ES384 拒绝）与 RSA 位数 / 指数边界；
- `backup_eligible` / `backup_state` / `aaguid` 解析与计数器分层策略。
