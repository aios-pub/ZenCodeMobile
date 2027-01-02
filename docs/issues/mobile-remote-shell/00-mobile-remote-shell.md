# 00 — 手机远控 App（Tauri 2 壳）：扫码直连、多账号管理

**What to build:** 用 Tauri 2 做一个 Android + iOS 薄壳 App，承载官方托管的 `/remote/v4` 手机远控页面（页面不改、资源不打包），在壳层提供：扫码 / 粘贴链接直连、多账号保险箱与凭据槽位切换、「账号 × 电脑」总览、Android 前台保活与 deep link。壳不创建 Agent / Host / 远程 session，一次只控制一台电脑。

**Blocked by:** 开发不受阻。发布受签名证书、Apple 开发者账号与本机网络镜像约束，见「外部依赖与风险」。

**Status:** in-progress（M0–M5 代码全部落地且 Android 真机主干已通 2027-01-01；真机验收矩阵与 M6 收尾进行中）

**Parent:** [Web 远程控制概览与外部 Relay 架构](../../../ZenCode/docs/web-remote-control/web-remote-control-architecture.md)（上游仓库 `../ZenCode`，本地相对链接；线上仓库内不存在此文件）

## 问题陈述

- 手机远控目前只有网页形态：桌面生成 `/remote/v4?app_version=<ver>&sid=<sid>&mid=<mid>&name=<hostname>` 二维码（不含任何凭据），手机浏览器打开、登录、配对。浏览器后台容易被系统暂停，没有桌面入口，也无法跨账号管理多台电脑。
- 仓库里的 `packages/android` 是 Relay V1 时代的 Kotlin 壳，对现网不可用：只放行 `zcode.z.ai/remote*` 路径，V2 的 OAuth 跳转被交给系统浏览器，登录无法在壳内完成；默认入口 `/remote` 线上已 307 到 `/cn/remote` 的 404；`applicationId` 仍是 `com.example.zcode_mobile`，无签名、无 CI，本机从未构建。没有 iOS 工程。
- 官方页面一次只持有一份凭据（单 `oauth:active_provider` / `oauth:browser_session`），设备列表按当前 JWT 所属账号返回。relay 的 HTTP 契约（`GET /api/v1/remote/device`、`POST /api/v1/remote/token`）按请求自带的 JWT 鉴权，协议层不要求客户端只有一个账号。

## 解决方案

壳只做四件事：导航与入口、凭据槽位、设备列表聚合、平台能力。远控页面、登录、配对、bridge 全部继续由官方页面与 relay 负责。

```text
┌─ Tauri 2 壳 ──────────────────────────────────────────────────────────┐
│ Rust core                                                            │
│   账号保险箱（Keychain / Keystore）← 多账号凭据的唯一 owner             │
│   入口解析 resolve_remote_intent(raw) ← 扫码 / 粘贴 / deep link 统一入口 │
│   relay_client：按账号 JWT 调 GET /api/v1/remote/device → 聚合总览      │
│   槽位脚本：capture_script / apply_script / clear_script               │
│ 启动页（本地打包，React + @zcode/ui）：账号、总览、扫码、设置            │
└──────────────┬────────────────────────────────────────────────────────┘
               │ 导航 + eval 槽位脚本（仅在远控页激活期间持有会话副本）
               ▼
   WebView：官方 https://zcode.z.ai/remote/v4（不改、不打包）
     └─ 登录门禁 / 设备列表 / 切换设备 / 单设备 bridge ─► relay ─► 桌面 Host
```

### 状态 owner

| 状态              | owner                                     | 说明                                                    |
| ----------------- | ----------------------------------------- | ------------------------------------------------------- |
| 账号凭据          | Rust 保险箱                               | 每账号一份完整槽位快照 + 资料；只进 Keychain / Keystore |
| 当前槽位          | Rust 写入 → 远控 origin 的 localStorage   | 仅是运行时副本；回到启动页即清空                        |
| 登录态真值        | 官方页面 `BrowserOAuthCredentialRepo`     | 壳只搬运键值，不解释 JWT 内容，仅读取过期时间           |
| 设备在线事实      | relay `GET /api/v1/remote/device`         | 壳缓存只用于展示，不轮询                                |
| 远控连接与 bridge | 官方页面 `WebRemoteControlEntry`          | 壳不持有 bridge，一次一台电脑                           |
| 二维码内容        | 桌面 `buildWebRemoteControlExternalQrUrl` | 壳只解析，不改写 `app_version`                          |
| Android 前台保活  | 壳的前台服务                              | 只降低进程被回收概率，不是业务事实源                    |

### 关键流程与事件顺序

**添加账号 / 登录捕获**

```text
启动页 ──「添加账号」──► 清空槽位 → WebView 导航 https://zcode.z.ai/remote/v4（无 sid）
  页面：无 JWT → 登录门禁 → 用户选 Z.AI / BigModel
  导航策略：https 放行，授权站与回调都留在 WebView 内 → 回调 /remote/v4?code&state
  页面：写入 oauth:browser_session / zcodejwttoken … → 回跳 → 设备列表
Rust on_page_load(finished，命中 /remote/*) ──► eval(capture_script)
capture_script：读取槽位键集合 ──IPC vault_capture──► Rust（仅 remote capability 放行）
Rust：与现有槽位哈希比对 → 有变化则按 user_id + provider 写入保险箱 → 刷新账号列表
```

**切换账号（应用槽位）**

```text
启动页 ──选择账号 X 的电脑 D──► Rust 读取 X 快照
  WebView 导航 /remote/v4（空槽位 → 页面只显示登录门禁，不发起建连）
  on_page_load(finished) → Rust eval(apply_script(X)) → 导航目标 URL（带 sid 或无 sid）
  页面：读到 X 的会话 → 直连 / 列表 → 用 X 的 JWT 申请 terminal token → 建连
壳：全程用启动页叠层或加载遮罩盖住首屏，不闪现登录门禁
```

**扫码直连与账号归属判定**（M4 起生效；M2 退化为直接导航）

```text
扫码 / 粘贴 / deep link ──raw──► resolve_remote_intent(raw)
  ├─ 非法 → 「这不是 ZenCode 远控链接」，不导航
  └─ RemoteTarget{app_version, sid, mid, name}
Rust：对每个未过期账号并行 GET /api/v1/remote/device
  ├─ 恰好一个账号含 device_sid = sid → 应用该账号槽位 → 导航目标 URL
  ├─ 无命中、全部账号有效   → 「这台电脑不属于已添加的账号」→ 添加账号 → 捕获 → 重新判定 → 自动继续
  ├─ 无命中、有账号返回 401 → 「需要重新登录 X 才能确认」→ 重登 → 重新判定
  └─ 命中但 online = false  → 仍导航；由页面呈现离线失败页与「选择其他设备」
```

### 产品规则（全局不变量）

- R1 官方页面不改、不打包。页面版本由网关按 `app_version` 选择，壳内不得缓存或替换页面资源。
- R2 多账号凭据的唯一 owner 是 Rust 保险箱；远控 origin 的 localStorage 只是当前槽位的运行时副本，回到启动页必须清空。
- R3 槽位 = `zcodejwttoken` 与所有 `oauth:*` 键的全量快照（`oauth_pending_logins` 除外）。不手工挑选键名，避免页面新增会话键后漏拷。
- R4 设备在线事实只来自 relay；壳缓存只用于展示并标注「可能已过期」。刷新时机：进入总览、手动刷新、回前台、捕获或切换账号后；不轮询。
- R5 一次只控制一台电脑（官方页面单 bridge）。总览可以跨账号，控制不能并行。
- R6 导航策略：本地 scheme 与 `https:` 放行；拒绝 `http:`（debug 构建的本地 / 局域网除外）、`file:`、`intent:`、`market:`。IPC：启动页拥有所需全部权限；`https://zcode.z.ai/remote/*` 只放行 vault bridge 命令。
- R7 入口白名单：release 只接受 `https://zcode.z.ai/remote/v4`，query 只保留 `app_version / sid / mid / name`；缺 `sid` 视为「打开远控」。`/remote`、`/remote/v3`、`/cn/remote`、其他 host 一律拒绝。debug 构建额外放行 localhost / 局域网的 `/remote/v4`，供 `pnpm dev:web-remote-control` 真机联调。
- R8 凭据只进 Keychain / Keystore；不写日志、不进二维码、不进剪贴板、不进 URL。日志里的账号标识只用哈希前缀。
- R9 壳不创建 Agent、Host 或 SSH / WSL / Docker session；不改变桌面 `desktop-continuous` 与手机 `web-remote-replayable` 的 owner 与恢复边界。
- R10 壳不复刻官方页面的设备列表、最近设备与切换设备逻辑；总览只做跨账号聚合与入口。
- R11 架构方向（2027-01-01 修订，随独立建仓）：`apps/mobile` 自包含 UI（零上游包依赖），禁止依赖上游 services / desktop / runtime 实现；Rust 侧只实现入口解析与 HTTP 设备列表，不实现 RPC / bridge 协议。

## 用户故事

1. 作为手机用户，我希望扫桌面二维码后直接进入那台电脑的任务首页，不再经过浏览器和手动登录，以便几秒内开始操作。
2. 作为手机用户，我希望未登录时扫码也能在登录后自动回到目标电脑，以便一次扫码完成全部流程。
3. 作为手机用户，我希望在 App 里添加多个 Z.AI / BigModel 账号，并在一个总览里看到每个账号下的电脑在线状态，以便不用反复退出登录。
4. 作为手机用户，我希望扫描属于另一个账号的二维码时 App 自动切到那个账号，以便不会出现「设备不属于当前账号」的失败页。
5. 作为手机用户，我希望某个账号登录过期时只提示重登那个账号，不影响其他账号。
6. 作为手机用户，我希望远控页在后台时尽量不被系统杀掉、回来后能恢复到最新状态，以便切出去查资料再回来继续。
7. 作为手机用户，我希望没有扫码条件时可以粘贴链接或点 deep link 进入，以便电脑不在身边也能用。
8. 作为桌面用户，我希望手机 App 不改变桌面已有的 continuous 主链路和权限边界，以便远控不会带来新的安全面。

## 范围与非目标

- 范围：Android 与 iOS 薄壳；扫码 / 粘贴 / deep link 入口；多账号保险箱与槽位；账号 × 电脑总览；Android 前台保活；发布身份与签名。
- 远控页悬浮「切换账号」chip（2027-01-02 增补）：壳在 webview 上方的原生 decorView 按钮（不进页面 DOM，R1 不受影响），点击回启动页账号区做无损切换；官方页面自身的「退出并切换」弹窗为上游行为、保持原样。
- 应用内检查更新（2027-01-02 增补）：启动页手动触发检查 GitHub Releases `releases/latest`，与当前版本比对（只比 `major.minor.patch` 数值，`-alpha` 等后缀视为同一版本号的预发布形态）；有更新则内联展示版本与说明并经系统浏览器下载 release 产物（固定签名，覆盖安装保留保险箱）。不做自动检查（无轮询，与 R4 同口径）、不自动下载、不静默安装。
- 桌面版：非项目目标（核心是手机端）；但工程为标准跨平台 Tauri 应用，用户可自行 `pnpm --dir apps/mobile tauri build` 打桌面包（移动端能力在桌面编译时不启用，产物无签名，CI 不发布）。
- 非目标：修改或自托管 `/remote/v4` 页面（OAuth 回调白名单与 relay 都在服务端）；在壳内实现 RPC / bridge / Agent；同屏并行控制多台电脑；远程推送通知（依赖服务端推送管道默认关闭且不在仓库，另立 issue）；桌面端任何行为改动。

## 里程碑总览

| #   | 里程碑          | 产出                                                                     | 预估  | 依赖  | 文档                                  |
| --- | --------------- | ------------------------------------------------------------------------ | ----- | ----- | ------------------------------------- |
| M0  | spec 与工具链   | 产品 spec；JDK 17 / SDK / NDK / iOS target；hello world                  | 2 d   | —     | [01](./01-spec-and-toolchain.md)      |
| M1  | 可登录的最小壳  | `apps/mobile`；壳内完成 OAuth；控制一次任务                              | 4–6 d | M0    | [02](./02-minimal-shell-login.md)     |
| M2  | 扫码 / 粘贴直连 | barcode 插件；统一入口解析；单账号扫码直连（v0.1）                       | 3–4 d | M1    | [03](./03-qr-paste-connect.md)        |
| M3  | 多账号保险箱    | 保险箱；捕获 / 应用 / 清空；账号列表与重登                               | 5–7 d | M1    | [04](./04-multi-account-vault.md)     |
| M4  | 账号 × 电脑总览 | Rust 聚合；总览页；扫码归属判定（v0.2）                                  | 4–5 d | M2 M3 | [05](./05-account-device-overview.md) |
| M5  | 平台能力        | 前台服务插件；deep link；iOS 后台验证                                    | 4–6 d | M3    | [06](./06-platform-capabilities.md)   |
| M6  | 发布工程        | applicationId / 签名 / 版本 / 图标；APK + TestFlight；下线遗留壳（v1.0） | 3–4 d | M4 M5 | [07](./07-release-engineering.md)     |

合计约 25–34 人日（单人，含真机验收）。v0.1（M1 + M2）即满足「扫码直连」的核心诉求。

## 外部依赖与风险

| 风险 / 依赖                                     | 影响                  | 应对                                                                                  |
| ----------------------------------------------- | --------------------- | ------------------------------------------------------------------------------------- |
| 官方页面 localStorage 键名变化                  | 捕获 / 应用失效       | R3 全量前缀快照；上游同步时关注 `packages/web/src/auth/browserOAuthCredentialRepo.ts` |
| OAuth 在 WebView 内的行为（外跳 App、区域登录） | 登录失败              | 区域登录已改为同页跳转；M1 真机验证 Z.AI / BigModel 各一次；失败则记录为阻塞          |
| JWT 无刷新流程                                  | 定期重登              | 保险箱按过期时间预判；只重登受影响账号                                                |
| Tauri 移动端 multiwebview 与返回键行为未验证    | 启动页叠层 / 返回交互 | M0 spike 书面结论后定稿                                                               |
| Android 无按账号隔离 WebView 存储               | 存储串号              | 已选槽位方案；R2 回到启动页即清空                                                     |
| 本机网络（Google Maven / crates.io / GitHub）   | 构建与 CI             | 镜像：Gradle aliyun、crates rsproxy、npm npmmirror；CI 视连通性决定                   |
| Apple 开发者账号、签名证书                      | 真机安装 / TestFlight | 开发期用免费 provisioning（7 天）；发布前申请                                         |
| 与官方 ZCode App 同机安装                       | 链接劫持 / 选择器     | 只用自有 scheme `zencode://`；applicationId 用 `dev.zencode.mobile`                   |

## 验证策略

- Rust 单测（`cargo test`，`apps/mobile/src-tauri`）：入口解析、槽位快照与脚本生成、设备列表响应解析与聚合、归属判定分支、过期判定。遵循 AGENTS.md，不新增 App 业务单测。
- 真机验收矩阵（每个里程碑的验收项）：Android 真机 + iOS 真机或模拟器；两个账号；在线 / 离线 / 多实例电脑；过期 JWT；弱网与断网。结果记录到对应里程碑的「验收记录」。
- 仓库门禁：`pnpm typecheck`、`pnpm lint`、`pnpm architecture:check --changed`、`cargo clippy -- -D warnings`、`cargo test`。真机验收未执行时如实标注 pending。
- 日志审计：`adb logcat` 与 Xcode console 全程检索 JWT、access token 片段，必须为零。

## Comments

- 2027-01-01：调查结论。线上探测：`/remote` → 307 → `/cn/remote` → 404，`/remote/v4` → 200，`GET /api/v1/remote/device` 无 JWT → 401。现有壳的登录阻断见 `packages/android/app/src/main/java/com/example/zcode_mobile/ui/RemoteControlApp.kt` 的 `shouldOverrideUrlLoading` 与 `RemoteControlUrlPolicy.kt` 的 `/remote` 前缀限制。桌面端已有向内嵌 WebView 注入同组凭据键的先例：`packages/ui/src/settings/model-provider-section/codingPlanEmbeddedWebview.ts`。本计划只含文档，未改代码。
- 2027-01-01：用户确认**统一 zencode 身份**：applicationId / iOS Bundle ID `dev.zencode.mobile`（对齐桌面 `dev.zencode.app`）、productName 与桌面显示名 `ZenCode`、deep link scheme `zencode://`。仓库目录与 GitHub 远端同名 `ZenCodeMobile`，仅为代码托管命名，与应用身份无关。身份在 M1 工程创建时即定稿（02 任务 1），M6 只核对签名 / 版本 / 图标，不再改身份。代码已推送 `github.com/aios-pub/ZenCodeMobile`，发版走 `.github/workflows/release.yml`（tag 触发）。

- 2027-01-02：定位表述更新（用户确认）：本项目为 **ZCode 非官方手机远程控制客户端**。上游 [aios-pub/zcode](https://github.com/aios-pub/zcode) 的 `zencode` 分支支持同一台电脑登录两个 ZCode 账号，本应用的「多账号保险箱 × 多设备控制」即为此场景定制。README 双语已按此重写（含 zencode 分支说明、功能、构建门禁、桌面自打包定位）；GitHub 仓库 description 同步更新。桌面版定位不变：用户可自行打包、非项目目标。
