# ZenCode 手机远控 App（Tauri 2 壳）

本文是当前有效实现的产品 spec。迭代计划与验收见 [docs/issues/mobile-remote-shell/](./issues/mobile-remote-shell/00-mobile-remote-shell.md)；上游契约以 `../ZenCode` 检出为准。

## 定位

Android + iOS 薄壳，承载上游托管的 `/remote/v4` 页面（页面不改、资源不打包），壳层提供扫码 / 粘贴 / deep link 直连、多账号保险箱与凭据槽位、「账号 × 电脑」总览、Android 前台保活。壳不创建 Agent / Host / 远程 session，一次只控制一台电脑。

## 状态 owner

| 状态              | owner                                     | 说明                                                    |
| ----------------- | ----------------------------------------- | ------------------------------------------------------- |
| 账号凭据          | Rust 保险箱                               | 每账号一份完整槽位快照 + 资料；只进 Keychain / Keystore |
| 当前槽位          | Rust 写入 → 远控 origin 的 localStorage   | 仅是运行时副本；回到启动页即清空                        |
| 登录态真值        | 上游页面 `BrowserOAuthCredentialRepo`     | 壳只搬运键值，不解释 JWT 内容，仅读取过期时间           |
| 设备在线事实      | relay `GET /api/v1/remote/device`         | 壳缓存只用于展示，不轮询                                |
| 远控连接与 bridge | 上游页面 `WebRemoteControlEntry`          | 壳不持有 bridge，一次一台电脑                           |
| 二维码内容        | 桌面 `buildWebRemoteControlExternalQrUrl` | 壳只解析，不改写 `app_version`                          |
| Android 前台保活  | 壳的前台服务                              | 只降低进程被回收概率，不是业务事实源                    |

## 产品规则（R1–R11）

- R1 上游页面不改、不打包。页面版本由网关按 `app_version` 选择，壳内不得缓存或替换页面资源。
- R2 多账号凭据的唯一 owner 是 Rust 保险箱；远控 origin 的 localStorage 只是当前槽位的运行时副本，回到启动页必须清空。
- R3 槽位 = `zcodejwttoken` 与所有 `oauth:*` 键的全量快照（`oauth_pending_logins` 除外）。不手工挑选键名。
- R4 设备在线事实只来自 relay；壳缓存只用于展示并标注「可能已过期」。刷新时机：进入总览、手动刷新、回前台、捕获或切换账号后；不轮询。
- R5 一次只控制一台电脑（上游页面单 bridge）。总览可以跨账号，控制不能并行。
- R6 导航策略：本地 scheme 与 `https:` 放行；拒绝 `http:`（debug 构建的本地 / 局域网除外）、`file:`、`intent:`、`market:`。IPC：启动页拥有所需全部权限；`https://zcode.z.ai/remote/*` 只放行 vault bridge 命令。
- R7 入口白名单：release 只接受 `https://zcode.z.ai/remote/v4`，query 只保留 `app_version / sid / mid / name`；缺 `sid` 视为「打开远控」。`/remote`、`/remote/v3`、`/cn/remote`、其他 host 一律拒绝。debug 构建额外放行 localhost / 局域网的 `/remote/v4`。
- R8 凭据只进 Keychain / Keystore；不写日志、不进二维码、不进剪贴板、不进 URL。日志里的账号标识只用哈希前缀。
- R9 壳不创建 Agent、Host 或 SSH / WSL / Docker session；不改变桌面 `desktop-continuous` 与手机 `web-remote-replayable` 的 owner 与恢复边界。
- R10 壳不复刻上游页面的设备列表、最近设备与切换设备逻辑；总览只做跨账号聚合与入口。
- R11 架构方向（2027-01-01 修订）：仓库独立后 `apps/mobile` 采用**自包含 UI**（React + TS，零上游包依赖——跨仓库 pnpm 依赖会拖累上游同步），仅允许类型级参考上游契约；仍然禁止依赖上游 services / desktop / runtime 实现。Rust 侧只实现入口解析与 HTTP 设备列表，不实现 RPC / bridge 协议。

## 关键流程

### 添加账号 / 登录捕获

```text
启动页 ──「添加账号」──► 清空槽位 → WebView 导航 https://zcode.z.ai/remote/v4（无 sid）
  页面：无 JWT → 登录门禁 → 用户选 Z.AI / BigModel
  导航策略：https 放行，授权站与回调都留在 WebView 内 → 回调 /remote/v4?code&state
  页面：写入 oauth:browser_session / zcodejwttoken … → 回跳 → 设备列表
Rust on_page_load(finished，命中 /remote/*) ──► eval(capture_script)
capture_script：读取槽位键集合 ──IPC vault_capture──► Rust（仅 remote capability 放行）
Rust：与现有槽位哈希比对 → 有变化则按 user_id + provider 写入保险箱 → 刷新账号列表
```

### 切换账号（应用槽位）

```text
启动页 ──选择账号 X 的电脑 D──► Rust 读取 X 快照
  WebView 导航 /remote/v4（空槽位 → 页面只显示登录门禁，不发起建连）
  on_page_load(finished) → Rust eval(apply_script(X)) → 导航目标 URL（带 sid 或无 sid）
  页面：读到 X 的会话 → 直连 / 列表 → 用 X 的 JWT 申请 terminal token → 建连
壳：全程用启动页叠层或加载遮罩盖住首屏，不闪现登录门禁
```

### 扫码直连与账号归属判定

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

## 环境与版本（M0 实测）

| 组件            | 版本 / 位置                                                          | 来源                |
| --------------- | -------------------------------------------------------------------- | ------------------- |
| JDK             | Temurin 17.0.21.1+2，`/Volumes/PSSD/dev/tools/jdk-17.0.21.1+2`       | tuna Adoptium 镜像  |
| cmdline-tools   | 12.0（build 11076708）                                               | dl.google.com 直连  |
| platform-tools  | 已安装                                                               | sdkmanager          |
| platform        | android-35                                                           | sdkmanager          |
| build-tools     | 35.0.0                                                               | sdkmanager          |
| NDK             | 28.2.13676358（r28c）                                                | sdkmanager          |
| Rust            | 1.98.1，rsproxy 已配置；iOS targets 安装记录见下                     | rustup              |
| Xcode           | 27.3 (27C47)                                                         | 本机已有            |
| Tauri CLI       | 2.13.1（spike 实测）                                                 | npmmirror           |
| CocoaPods       | 1.17.0                                                               | brew（tuna 瓶子）   |
| xcodegen        | 2.49.1                                                               | brew（tuna 瓶子）   |
| Android 模拟器  | emulator + system-images;android-35;google_apis;arm64-v8a，AVD `spike35` | sdkmanager      |
| SDK / NDK 根    | `/Volumes/PSSD/dev/android-sdk`                                      | scripts/env.sh 汇总 |

网络事实：dl.google.com、services.gradle.org、repo.maven.apache.org、tuna / tencent / aliyun 镜像、rsproxy、npmmirror 直连可达；github.com 不稳定；static.rust-lang.org 慢（iOS target 安装改走镜像时记录于此）。

## 已定稿决策（M0 Spike 结论，2027-01-01 实测）

- **(a) 启动页叠层不可用 → 单 webview。** Tauri CLI 2.13.1 + Android 模拟器 API 35 实证：命令线程创建第二个 webview 返回 `runtime error: failed to create window`（复现通道与截图见 01 验收记录）。M1 采用**单 webview + 导航 + 加载遮罩**：启动页与远控页之间用导航切换，凭据槽位写入后导航到目标 URL，加载期以遮罩盖住登录门禁。文档所称移动端多窗口支持（Android 12L+/iOS 13+）与实测不符，不作为依据。
- **(b) 返回键默认行为 = 结束 Activity**（`KEYCODE_BACK` 后进程退出）。M1 必须拦截返回键实现「回到启动页」；iOS 返回手势在 M1 真机阶段验证。
- **(c) 插件版本**：barcode-scanner 2.5.0、deep-link 2.6.3（Tauri CLI 2.13.1 配套）。deep-link 只注册自有 scheme `zencode://`（Universal Links 需上游域名放关联文件，不采用）。
- **(d) Android path resolver 时序**：`app_data_dir()` 在 setup 与 Resumed 阶段均失败（三次探测实证）。R2 的「回到启动页清空槽位」必须在**页面导航/加载事件之后**执行 eval，不得在 setup 期间写 localStorage。
- **(e) Android 系统栏避让（2027-01-01 实测定稿）**：模板 `MainActivity` 的 `enableEdgeToEdge()` 会让 WebView 内容顶进状态栏（时钟压住远控页顶栏）。上游页面为浏览器设计、无法自行避让，壳内移除该调用（`scripts/post-android-init.sh`，init 后运行，本地与 CI 共用）。不做 opt-out 开关或 insets 兜底分支：WebView 壳由系统栏避让内容是成熟稳态；M5 评估 insets-aware 时再议。
- **(e) 构建**：Android 目标限定 `--target aarch64`（增量 3–5 分钟；四 ABI 全量仅发布时构建）；`tauri ios build --target` 取值 `aarch64 / aarch64-sim / x86_64`。iOS 模拟器运行验收待重启（CoreSimulatorService ENOMEM）与 runtime 下载完成后补做。
