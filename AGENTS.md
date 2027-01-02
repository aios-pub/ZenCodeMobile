> [!NOTE]
> 面向执行代理的项目规则。上游 ZenCode 仓库位于 `../ZenCode`（本仓库刻意独立，避免上游同步冲突）。

## 定位

`ZenCodeMobile` 是 ZenCode 手机远控的独立壳工程：Tauri 2（Android + iOS）薄壳，承载上游托管的 `/remote/v4` 页面。产品规则、状态 owner、里程碑与验收标准以 `docs/issues/mobile-remote-shell/00-mobile-remote-shell.md` 为准（R1–R11）；行为改动前先更新对应 spec / issue 文档。

## 上游引用边界

- 远控页面契约、Relay V2、`/remote/v4` 路由、桌面二维码格式都是上游事实：以 `../ZenCode` 当前检出为准，不在本仓库复述或复制源码。
- 计划文档中出现的 `packages/...`、`docs/...` 路径默认指上游仓库；本仓库仅拥有 `apps/`（壳应用）与自身 `docs/`。
- 上游 localStorage 凭据契约（以 `../ZenCode/packages/web/src/auth/browserOAuthCredentialRepo.ts` 当前检出为准）：**主会话是单个 JSON blob `oauth:browser_session`**（`{version:1, provider, userInfo:{id,username,displayName}, zcodeJwtToken, revision}`），登录成功只写它；旧的独立 `zcodejwttoken` + `oauth:active_provider` + `oauth:<provider>:user_info` 只剩兼容读取。壳的捕获/解析必须两种布局都认、blob 优先（`vault::session_material`）。**改契约相关代码前先 grep 上游该文件的 `localStorage.setItem` 调用点，不以本仓库旧文档或旧测试为准**——v0.7.8–v0.7.16 捕获只认旧布局导致保险箱恒空、真机"切换账号"无账号可切，就是只按文档假设契约的后果。
- 上游远控页路由（`packages/web/src/web-remote-control/app/webRemoteControlEntry.ts`）：「选择电脑」= `/remote/v4` 无 `sid`；选中电脑后 `history.replaceState` 写入 `sid/mid/name` 进任务页，返回时删掉。SPA 切换不触发 `on_page_load`，壳侧按 URL 判断的 UI 须用 `webview.url()` 轮询同步（Android 走 JNI `WebView.getUrl()`，反映 replaceState）。

## 工程与验证

- Node 版本随本机 Node 24；包管理用 pnpm；Rust 工具链走 `~/.cargo`（rsproxy 已配置）。构建环境变量统一由 `scripts/env.sh` 提供（JDK 17、ANDROID_HOME、NDK_HOME），不在文档中散落绝对路径。
- Rust 改动必须跑 `cargo test --manifest-path apps/<app>/src-tauri/Cargo.toml` 与 `cargo clippy -- -D warnings`；前端改动必须跑 `pnpm typecheck`、`pnpm lint`。真实结果如实报告，已有失败不写成通过。
- **Tauri v2 ACL 三件套（已三次踩坑）**：新增 app 命令必须同时改三处——`invoke_handler` 注册、`build.rs` 的 `AppManifest::commands`（自动生成 `allow-<命令连字符化>` 权限，无 `app:` 前缀）、capability 的 `permissions`；缺一即 "not allowed / Command not found"。移动专属插件 crate 通常是 `#![cfg(mobile)]`，注册行必须包 `#[cfg(mobile)]` 块并配 `#[allow(unused_mut)]`。
- **gen/ 是每次 init 重新生成的**：任何对 `src-tauri/gen/**` 的修改都必须落进 `apps/mobile/scripts/post-android-init.sh`（图标同步、enableEdgeToEdge 移除等），该脚本在本地与 CI 的 init 之后、build 之前运行；脚本必须跨平台（macOS `sed -i ''` 在 GNU/Linux 不兼容，用 perl）。
- **run_mobile_plugin 主线程死锁（v0.7.8 真机白屏根因）**：`PluginHandle::run_mobile_plugin`（同步）会把 JNI 调用投递到 Android 主线程并阻塞等结果；on_page_load 回调与**同步命令**都在主线程执行——直接调 = 死锁。要么投 `std::thread::spawn`，要么把命令改 `async`（跑线程池），要么用 `run_mobile_plugin_async`。
- **Kotlin 插件参数类两条铁律（v0.7.10–v0.7.14 chip 缺失与 Keystore 加密从未生效的共同根因）**：`invoke.parseArgs(X::class.java)` 走纯 Jackson（无 kotlin 模块），参数类必须 ①无参构造 + `var` 字段（`data class(val …)` 报 "no Creators"）且 ②标注 `@InvokeArg`——Tauri 运行时 consumer-rules 只 keep `@TauriPlugin` 类、`@Command` 方法和 `@InvokeArg` 类，缺注解时 release 变体（`optimization.enable = true`）的 R8 会把无直接引用的构造/字段全部裁掉，同样 "no Creators"。debug 变体不跑 R8，**该类问题只在 release 复现**：插件改动必须用 release 变体在模拟器冒烟，`gen/android/app/build/outputs/mapping/universalRelease/mapping.txt` 可直接核对参数类是否只剩空壳。Rust 侧 `persist()` 等带"宁明文不丢凭据"回落的设计会把插件失败静默成降级行为——验证加密必须查落盘（`adb root` 后 ls，或 debug 包 `run-as`），不能只看功能可用。
- 真机验收项未执行时保持未勾选并标注原因，不以模拟器通过冒充真机结果。模拟器诊断通道：**本地 `tauri android build` 出的 release 包也带 CDP**（Tauri CLI 在未设置 `CI` 环境变量时自动开 devtools，CI 产物才关），不必为 CDP 回退 debug 包；`adb forward tcp:9222 localabstract:webview_devtools_remote_<pid>`，用 Node 全局 `WebSocket` 发 `Runtime.evaluate` 即可往真实 zcode.z.ai origin 写 localStorage / 触发 `history.replaceState`。模板应用无 `window.__TAURI__`，IPC 走 `window.__TAURI_INTERNALS__.invoke`；`input tap` 用物理像素且键盘弹出会重排视口（有账号卡片时启动页按钮下移）。debug 包 180MB+，模拟器存储紧张时优先用 release 包。
- 修复 bug 时用中文注释说明原因和依据；发现设计缺陷先与用户对齐，不加兜底分支。
- 凭据（JWT、access token、keystore）不进日志、不进文档、不进提交。`key.properties` 与 keystore 必须在 `.gitignore` 内。
- 提交信息用英文、遵循 Conventional Commits（`feat/fix/docs/chore/ci/refactor(scope): summary`）；README 双语（英文主文档 + README.zh-CN.md），spec / issue 工作文档保持中文。

## 命令

| 用途 | 命令 |
| --- | --- |
| 环境变量 | `source scripts/env.sh` |
| 壳应用开发 | `pnpm --dir apps/mobile tauri dev`（按里程碑实际命令为准） |
| Rust 测试 | `pnpm test:rust` |
| 构建 | `pnpm build:android` / `pnpm build:ios`（M0 起逐步落地） |

命令以各 `package.json` 与 `Cargo.toml` 实际内容为准，不假定存在尚未创建的脚本。
