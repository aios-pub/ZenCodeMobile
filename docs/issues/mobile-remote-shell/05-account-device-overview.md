# 05 — M4：账号 × 电脑总览与扫码归属判定

**What to build:** Rust 按账号并行拉取 relay 设备列表并聚合，启动页显示「账号 → 电脑 → 连接」总览；扫码先判定目标电脑属于哪个账号，再切换槽位直连。与 M3 合为 v0.2。

**Blocked by:** [03](./03-qr-paste-connect.md)、[04](./04-multi-account-vault.md)。

**Status:** in-progress（总览与归属判定已落地；真机矩阵待验）

**Parent:** [手机远控 App（Tauri 2 壳）](./00-mobile-remote-shell.md)

## 任务

1. `relay_client.rs`：reqwest（rustls）调用 `GET /api/v1/remote/device`，`Authorization: Bearer <JWT>`；解析 `{ code, msg, data }`，`code != 0` 为业务错误；401 → `ReauthRequired`，网络 / 5xx / 非法响应 → `Unreachable`。Rust 类型镜像 `packages/shared/src/web-remote-relay/contract.ts` 的 device 结构：`device_sid`、`device_mid`、`online`、`created_at`、`meta { name, platform, version }`。
2. 聚合：
   - 对每个未过期账号并行请求；单账号失败不影响其他账号，分组内显示错误态。
   - 按 `device_mid` 聚合为电脑项，在线优先、名称排序；同 MID 多个在线 SID 展示「N 个连接」，可展开选择。
   - 缓存上次成功结果用于离线展示，并标注「可能已过期」（R4）。
3. 刷新触发：进入总览、手动刷新、回前台、捕获或切换账号后；请求中禁用刷新；不轮询（R4）。
4. 总览 UI：按账号分组；电脑行含平台图标、名称、「macOS · ZenCode x.y.z」或「离线」；离线灰显不可点；账号「需重新登录」行提供重登入口；点击在线设备 = 应用槽位 + 导航带 `app_version / sid / mid / name` 的目标 URL（`app_version` 取二维码原值或壳内默认，不按壳版本改写）。
5. 扫码归属判定（00 图 (3)）：
   - 恰好一个账号含 `device_sid = sid` → 应用槽位 → 直连。
   - 无命中、全部账号有效 → 提示「这台电脑不属于已添加的账号」→ 添加账号 → 捕获 → 重新判定 → 自动继续。
   - 无命中、有账号 401 → 提示「需要重新登录 X 才能确认」→ 重登 → 重新判定。
   - 命中但 `online = false` → 仍导航，由页面呈现离线失败页。
   - 判定期间显示「正在确认所属账号」；结果缓存到本次导航结束，避免重复请求。
6. 替换 M2 的「直接导航」：扫码与粘贴统一先走归属判定。
7. 不复刻官方设备列表与最近设备逻辑（R10）：总览只做聚合与入口；进入页面后的列表、切换设备、最近设备仍由官方页面负责。

## 验收标准

- [ ] 两账号各 1–2 台电脑（含一台离线、一台多实例）→ 总览的名称、平台、在线态、连接数与各账号官方页面逐项一致。
- [ ] 桌面开启 / 关闭远控 → 手动刷新或回前台后状态更新；抓包确认无轮询请求。
- [ ] 当前槽位为 A，扫描属于 B 的二维码 → 自动切换到 B 并直连，全程不出现 `device-not-owned` 页面。
- [ ] 扫描未添加账号的二维码 → 提示添加 → 登录 → 自动继续直连。
- [ ] 账号 A 的 JWT 过期 → 总览 A 分组显示「需重新登录」，B 分组正常；此时扫描归属不明的二维码 → 提示先重登 A。
- [ ] 断网 → 显示缓存并标注「可能已过期」，不显示为「全部离线」；恢复网络后刷新成功。
- [ ] 单账号 relay 返回业务错误 → 仅该分组显示错误，其他分组可用。
- [ ] Rust 单测：响应解析（成功 / 业务错误 / 401 / 5xx / 非法 JSON）、按 MID 聚合与排序、归属判定四分支、过期账号跳过。
- [ ] `cargo clippy -- -D warnings`、`cargo test`、`pnpm lint`、`pnpm typecheck` 通过。

## 验证方式

真机 + 两台桌面（或一台桌面两账号切换）验收；聚合与判定用 `cargo test`，HTTP 用本地假 relay（可复用 `docs/web-remote-control/relay-v2-pairing.md`「共用假 relay」的响应形状）。真机验收未执行前保持 pending。

## 预估

4–5 人日。

## 进度记录（2027-01-01，版本 0.5.0-alpha，tag `v0.5.0-alpha`）

- **实现**：`relay_client.rs`（Relay V2 HTTP：GET device + Bearer JWT，401→REAUTH_REQUIRED/Business/Unreachable 分类，类型镜像上游 contract）；命令 `overview_fetch`（按账号拉取，debug 下 provider=="fake-relay" 路由本机假 relay `127.0.0.1:8888`）、`plan_scan_target`（扫码归属判定，纯逻辑 `pick_account_for_sid` 单测 5 分支）、`connect_device`（再过 R7 白名单 + Pending::Apply 携带 target_url）。启动页新增「电脑」区：按账号分组、平台/版本/在线绿点、离线灰显、刷新 + 回前台刷新（visibilitychange，不轮询）；扫码改走归属判定四分支文案。
- **ACL 追加教训**：每个新 app 命令都必须同时进 build.rs `AppManifest::commands` 与 default capability——`overview_fetch` 首测即被拒（与 M3 同类错误，第三次发生，写进 AGENTS 备忘）。
- **模拟器验证（fake-relay + CDP，截图）**：注入 provider=fake-relay 测试账号 → 总览返回「李进的 MacBook（在线）+ Home PC（离线）」，UI 绿点/灰显正确；「李进」组对生产 relay 401 → 正确显示重登错误。点设备行 `connect_device` → 槽位写入 → 页面加载。
- **重要行为确认（非缺陷）**：fake JWT 触发官方页面 401 → **页面自行清除本地会话并回退无 sid 登录门禁**（上游文档「token 401 清本地会话」安全行为）——这反向证明了槽位写入与页面读取整链路工作。「页面接受真实会话」归真机验收。
- **待真机（用户）**：真实登录 → 总览显示真实设备 → 点设备直连；扫码真机相机 + 归属判定四分支；切后台保活效果。
- 待办（M4 收尾）：扫码无命中→添加账号→自动继续直连（当前只提示）；总览离线缓存展示（R4 缓存标注「可能已过期」）。

## Comments

- 2027-01-01：建立。v0.2 = M3 + M4。
