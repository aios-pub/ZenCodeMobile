# 02 — M1：可登录的最小壳

**What to build:** 新建 `apps/mobile`，壳内加载官方 `/remote/v4`，OAuth 全程留在 WebView 内完成，登录后能进入任务首页并控制一次任务，并能回到启动页。

**Blocked by:** [01](./01-spec-and-toolchain.md) 的 Spike 结论。

**Status:** in-progress（壳+登录捕获+返回键已落地，Android 真机主干已通；验收矩阵待逐项勾选）

**Parent:** [手机远控 App（Tauri 2 壳）](./00-mobile-remote-shell.md)

## 任务

1. 工程接入（修订：仓库独立后不做 pnpm workspace，`apps/mobile` 自带独立 lockfile，与 CI APP_DIR 单目录构建一致）；`apps/mobile/package.json`（Vite + React + TS）、`vite.config`、`src-tauri`（tauri 2、tauri-build、serde、reqwest + rustls，禁止 openssl 以便交叉编译）。启动页图标用上游桌面同款紫罗兰图标（`../ZenCode/packages/desktop/build/icons/1024x1024.png`，`tauri icon` 生成全平台）。**身份在创建时即定稿（2027-01-01 用户确认统一 zencode，M6 只核对不再改）**：identifier / applicationId / iOS Bundle ID = `dev.zencode.mobile`（对齐桌面 `dev.zencode.app`），productName 与桌面显示名 = `ZenCode`，deep link scheme = `zencode://`。根 `package.json` 增加 `dev:mobile`、`build:mobile`、`test:mobile`（`cargo test --manifest-path apps/mobile/src-tauri/Cargo.toml`）。
2. 导航策略（R6）：`on_navigation` 放行本地 scheme 与 `https:`；拒绝 `http:`（debug 构建的本地 / 局域网除外）、`file:`、`intent:`、`market:`。被拒绝的导航不打开系统浏览器，只提示。
3. Capability：`local-launcher`（启动页，core 与所需插件权限）。远程页在此阶段不放行任何 IPC。
4. 启动页：品牌、单一「打开远控」入口、加载态、错误态、重试。修订（R11）：自包含简版 UI（zh-CN 文案，内联样式），不引上游组件库；i18n 随 M2 补。
5. 打开远控：清空槽位（R2）→ 导航 `https://zcode.z.ai/remote/v4`（无 sid）。页面自行完成登录门禁、最近设备直连或设备列表。
6. 回到启动页（2027-01-01 范围修订）：M1 交付——启动页即 App 入口（杀进程重开即回启动页）；iOS 侧边滑动手势天然按 WebView 历史返回。**Android 返回键拦截延期到 M5**（需自定义 MainActivity 模板 / 插件，本里程碑不加兜底分支），M1 期间 Android 返回键行为 = 退出 App（Spike (b) 实证）。`clear_script` 属 M3 槽位能力，M1 尚无槽位。
7. 遮罩：按 01 的 Spike (a) 结论实现。远控页加载期间启动页保持可见，避免白屏与登录门禁闪现。
8. 架构治理：按 `.agents/skills/architecture-governance/SKILL.md` 登记新模块边界（R11）；`pnpm typecheck`、`pnpm lint`、`pnpm architecture:check --changed` 纳入本模块。

## 验收标准

- [ ] Android 真机：点「打开远控」→ 登录门禁 → 选 Z.AI → 授权 → 回到 `/remote/v4` → 显示设备列表；全程不跳出系统浏览器（`shouldOverrideUrlLoading` 同类问题不再出现）。
- [ ] iOS 真机或模拟器：同上；Z.AI 与 BigModel 两条登录路径各验证一次。
- [ ] 已登录桌面（同账号、已开启远控）：从列表选中电脑 → 任务首页 → 打开一个任务并发送一条输入 → 桌面收到并执行。
- [ ] 杀进程重开：点「打开远控」直接进入设备列表，不再要求登录（远控 origin 的 localStorage 会话仍在）。
- [ ] 回到启动页后，远控 origin 的 localStorage 中 `zcodejwttoken` 与 `oauth:*` 为空（`chrome://inspect` 或 `eval` 验证）。
- [ ] 再次进入远控页：页面重新建连并同步到最新状态；桌面 continuous 主链路不受影响。
- [ ] 被拒绝的导航（`http://` 外部站、`intent://`）不打开系统浏览器，有提示。
- [ ] `adb logcat` 与 Xcode console 无 JWT、access token 明文。
- [ ] `pnpm typecheck`、`pnpm lint`、`pnpm architecture:check --changed`、`cargo clippy -- -D warnings` 通过。

## 验证方式

真机验收为主，结果记录到下方「验收记录」。未执行的项保持未勾选并标注原因。

## 预估

4–6 人日。

## Comments

- 2027-01-01：建立。本里程碑只修通链路，不含扫码与多账号。
- 2027-01-01 模拟器验收（Android API 35，截图 + CDP 取证）：
  - 启动页渲染正常：紫罗兰图标、标题、「打开远程控制」按钮。
  - 点按钮 → 单 webview 导航到官方 `https://zcode.z.ai/remote/v4` → 未登录正确渲染登录门禁（Sign In To Continue，China/Global 双区 + 授权按钮）。
  - **重要发现并已修复**：裸 `/remote/v4`（缺 `app_version`）会被官方页面判为 "Mobile Connection Invalid / Missing relay parameters"；resolver 现在自动补 `app_version`（M1 默认 4.2.0，与上游桌面检出一致，M4 改动态获取），单测覆盖。
  - 诊断通道：debug 构建的 WebView CDP（`adb forward tcp:9222 localabstract:webview_devtools_remote_<pid>`）；DPR 2.625，`input tap` 需按物理像素换算。
  - 待真机（用户）：登录流程、会话保持、杀进程重开；返回键 = 退出 App（修订范围，M5 拦截）。
- 2027-01-01 真机反馈修复——启动图标四边大量空白（对照「传统图标 100% 显示」）：根因有二。
  ① `post-android-init.sh` 只同步 `ic_launcher*.png`，`tauri icon` 生成的 `mipmap-anydpi-v26/ic_launcher.xml` 与 `values/ic_launcher_background.xml` 未进 gen/，API 26+ 启动器把 `ic_launcher.png` 按 legacy 图标缩小套边框渲染；
  ② `tauri icon` 产物几何偏差：legacy 图形仅占画布 71%（四周烘入透明边），foreground 图形占 108dp 画布约 90dp（超启动器 72dp 可视窗，启用 adaptive 后边缘反被裁）。
  修复：新增 `apps/mobile/scripts/normalize-android-icons.py`（Pillow，本机规范化后产物提交；重跑 `tauri icon` 后需重跑该脚本）——legacy 全出血、round 圆形蒙版、foreground 图形精确占中央 2/3（= 72dp 可视窗）；init 脚本补齐 adaptive 三件套同步（15 PNG + anydpi-v26 XML + 背景色，共 17 文件）。
  已验证：PNG 几何实测达标（legacy content 100%、foreground 图形落于 72–360/432px 窗口）、XML 语法与资源引用静态校验通过、init 脚本幂等重跑通过、`bash -n` 通过。
  **pending（构建与真机）**：ZCode 会话读 `/Volumes/PSSD/dev` 的 SDK/NDK 被 macOS TCC 拒绝（EPERM，宿主 App 未获该路径授权），APK 构建验证与真机启动器视觉复验需在用户终端执行 `source scripts/env.sh && pnpm --dir apps/mobile tauri android build --debug --target aarch64` 后确认；或给 ZCode 授予磁盘访问权限后由代理重跑。
- 2027-01-01 真机复验与图标白角修复（承接上条）：空白边已消除（adaptive 三件套生效），残留**四角白色缝隙**。根因：前景图形自身圆角（约 22%）小于启动器蒙版圆角，圆角缝隙露出 background 层（tauri icon 给的 #FFFFFF）。修复：`normalize-android-icons.py` 前景改为**自扩展底**（图形放大到整块 108dp 画布作底 + 设计尺寸图形居中叠加，缝隙处渐变同源无缝，Z 字保持设计比例），兜底底色改图形均色 #6B59C0（正常不露底）；源图 alpha=1 杂散蓝像素按 alpha≥10 阈值剔除。同轮：启动页 logo 资产 `public/zencode-icon.png` 从 128px 换 512px 源（CSS 96px @3x DPR 需 288px 物理像素，128px 发虚）。已验证：xxxhdpi 可视窗四角像素采样全为紫色渐变（85,62,189 / 66,44,169）、gen 17 文件重同步、cargo test/clippy/tsc 通过。待真机：启动器四角视觉复验。
