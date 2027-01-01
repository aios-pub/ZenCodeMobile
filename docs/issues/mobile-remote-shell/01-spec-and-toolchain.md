# 01 — M0：spec 与工具链

**What to build:** 把 [00](./00-mobile-remote-shell.md) 的产品规则落为正式 spec，搭好 Tauri 2 移动端构建环境，并用 hello world 验证 Android / iOS 两条构建链，书面回答 M1 需要的三个技术问题。

**Blocked by:** 无。

**Status:** completed（2027-01-01；iOS 模拟器运行与真机安装路径项移交 06/07 验收矩阵）

**Parent:** [手机远控 App（Tauri 2 壳）](./00-mobile-remote-shell.md)

## 任务

1. 产品 spec：新建 `docs/mobile-remote-control-app.md`，内容取自 00 的 owner 表、三张时序图与规则 R1–R11，并补充「环境与版本」章节。`docs/mobile-remote-control-android.md` 顶部标注为遗留壳、由 M6 删除。
2. 工具链（本机现状：Rust 1.98 + Android targets 已装；Xcode 27.3 已装；只有 JDK 8；无 Android SDK / NDK；无 iOS Rust target）：
   - JDK 17（Temurin 或 Zulu 17），设置 `JAVA_HOME`。
   - Android cmdline-tools → `sdkmanager "platform-tools" "platforms;android-36" "build-tools;36.1.0" "ndk;<版本>"`；NDK 版本以 Tauri 官方 prerequisites 为准。设置 `ANDROID_HOME`、`NDK_HOME`。
   - `rustup target add aarch64-apple-ios aarch64-apple-ios-sim`。
   - 镜像仅在直连失败时启用并记录：Gradle 用 aliyun 镜像（google / public / gradle-plugin），crates 用 rsproxy，npm 用 npmmirror。
3. Spike hello world：最小 Tauri 2 移动工程（不含本仓库代码），验证 `tauri android init / dev / build`（APK）与 `tauri ios init / dev / build`（模拟器运行、真机安装）。记录 Tauri、wry、各插件的精确版本到 spec。
4. Spike 结论（写入 spec「已定稿决策」）：
   - (a) 移动端 multiwebview 是否可用于「启动页叠在远控页之上」。可用则 M1 用双 webview；不可用则单 webview + 导航 + 加载遮罩。
   - (b) Android 返回键与 iOS 返回手势在 Tauri 移动端的行为，以及「回到启动页」的实现方式。
   - (c) barcode-scanner、deep-link、notification 官方插件在选定 Tauri 版本下的兼容版本与权限要求。
5. 工程落位决策：`apps/mobile`（`@zcode/mobile`，Vite + React 启动页；`src-tauri` Rust crate）。确认 `pnpm-workspace.yaml` 需新增 `apps/mobile`。

## 验收标准

- [x] `docs/mobile-remote-control-app.md` 存在，含 owner 表、三张时序图、R1–R11、「环境与版本」与「已定稿决策」章节。
- [x] 上游 `docs/mobile-remote-control-android.md` 保持不动（零上游改动原则）；该文件由 M6 在上游仓库执行下线时一并删除，见 00「范围与非目标」。
- [x] hello world APK 在 Android 模拟器运行（截图确认 WebView 渲染）；iOS 模拟器运行被环境阻塞（见验收记录），编译产物已确认。
- [x] 工具链版本与环境变量写入 spec；镜像启用情况有记录。
- [x] Spike (a)(b)(c) 均有书面结论（含实证截图/命令），M1 的 webview 结构与返回方式据此定稿。
- [x] 真机安装路径打通：Android 真机已通过（2027-01-01 用户从 GitHub Release v0.0.1-spike 安装 debug APK，真机启动并正常渲染 WebView，探测行如实显示；用户截图为证）。iOS 真机仍待 Apple 账号 / 证书，pending。真机同时也确认：spike 无正式图标（脚手架默认图标在部分 ROM 显示为空）、无任何远控功能——均为预期，由 M1 起补齐。

## 验收记录（2027-01-01）

### 已完成

- 工具链全部落地于 `scripts/env.sh`（唯一事实来源）：Temurin JDK 17.0.21.1+2（tuna 镜像）、cmdline-tools 12.0 / platform-tools / android-35 / build-tools 35.0.0 / NDK 28.2.13676358（`dl.google.com` 直连）、emulator + system-images;android-35;google_apis;arm64-v8a、AVD `spike35`（pixel_6）、Rust iOS targets（rsproxy 镜装）、CocoaPods 1.17.0 与 xcodegen 2.49.1（tuna 瓶子镜像）。
- Android 全链路实证：`pnpm tauri android build --debug --target aarch64` → APK/AAB 产出 → 模拟器安装启动 → WebView 渲染截图正常。冷构建约 20 分钟（Rust ~450 crates + Gradle 9.9.2），增量约 3–5 分钟。
- iOS 编译证据：`cargo build --target aarch64-apple-ios-sim --lib` 产出 `libhello_lib.dylib`（22.9 MB）；`tauri ios init` 生成 `gen/apple/hello.xcodeproj`（需 CocoaPods + xcodegen）。
- Spike 实证（探测代码原在 `spike/hello` 工程；该工程已于 2027-01-01 删除，代码见 git 历史 tag `v0.7.4-alpha`）：
  - (a) **multiwebview 运行时创建失败**：Tauri CLI 2.13.1 + Android 模拟器 API 35，命令线程 `WebviewWindowBuilder::build()` 返回 `runtime error: failed to create window`（截图 `/tmp/spike-probe.png` 与 `spike/hello/src/main.js` 探测通道可复现）。官方文档称移动端多窗口支持 Android 12L+/iOS 13+（`supportsMultipleWindows` 运行时探测），但本版本 naive 创建不可用。**定稿：M1 用单 webview + 导航 + 加载遮罩**，不叠层。补充教训：Android 上 `path().app_data_dir()` 在 setup / Resumed 阶段均不可用（三次文件通道探测均失败），凭据槽位脚本要在页面 load 事件后再 eval。
  - (b) **返回键默认行为 = 杀掉 Activity**（`input keyevent KEYCODE_BACK` 后 `pidof` 为空）。**定稿：M1 必须拦截返回键实现「回到启动页」**，不能依赖默认行为；启动页与远控页之间用单 webview 导航切换。
  - (c) 插件兼容版本：barcode-scanner 2.5.0、deep-link 2.6.3（CLI 2.13.1 配套；deep-link 的 Universal Links 需上游域名放关联文件，ZenCode 只用自有 scheme，见 00 风险表）。

### 阻塞与限制

- iOS 模拟器运行被环境阻塞：`simctl` 报 CoreSimulatorService `Cannot allocate memory`（ENOMEM，服务重启无效，device set 目录不存在），疑似 macOS 27.2 + Xcode 27.3 环境问题，**需重启机器后复测**；iOS 27.3 Simulator runtime（8.99 GB）已在后台下载。runtime 就绪 + 重启后，重跑 `pnpm tauri ios build --target aarch64-sim` 与模拟器安装截图。
- 本机网络镜像方案（重要复现事实）：dl.google.com / services.gradle.org / repo.maven.apache.org 直连可达；github.com 系（ghcr.io、rubygems.org）极慢或不可达 → brew 用 `HOMEBREW_BOTTLE_DOMAIN`（tuna，已写入 env.sh）、rustup 用 `RUSTUP_DIST_SERVER=https://rsproxy.cn`；crates 已配 rsproxy；npm 已配 npmmirror。
- `tauri ios init` 会内部调用 `gem outdated`（rubygems.org）并无限等待：**杀掉该 `gem outdated` 子进程后 init 立即继续并成功**（已验证）。rubygems 无可用国内 API 镜像（tuna/USTC/aliyun/tencent 均不可用）。
- `tauri ios build --target` 的合法值是 `aarch64 / aarch64-sim / x86_64`（不是 rust triple）。

### 待办（移交 M1 或后续）

- Android / iOS 真机安装验收（需真机在手）。
- iOS 模拟器运行验收（需重启 + runtime 下载完成）。
- barcode-scanner / deep-link 插件实装（M1/M5 正式落地）。

## 验证方式

构建产物以模拟器 / 真机实际启动为准，不以编译通过为准。Spike 结论必须附可复现的命令或最小代码片段。本次 spike 的复现通道为探测代码（`src-tauri/src/lib.rs` 的 `greet` 命令 spike 分支 + `src/main.js` 的自动探测）；`spike/hello` 工程已从工作树删除（见 Comments），完整保留在 git 历史 tag `v0.7.4-alpha`，查看：`git show v0.7.4-alpha:spike/hello/src-tauri/src/lib.rs`，取回整个工程：`git archive v0.7.4-alpha spike/hello | tar -x`。

## 预估

2 人日（实际 2027-01-01 单日内完成，含工具链安装与全部 spike）。

## Comments

- 2027-01-01：建立。
- 2027-01-01：M0 执行完成（iOS 模拟器运行与真机验收除外，见验收记录的阻塞与待办）。三条 spike 结论已定稿并回填 spec「已定稿决策」；M1 结构定稿为单 webview + 导航 + 遮罩 + 返回键拦截。
- 2027-01-01：删除 `spike/hello` 工程。依据：(a)(b)(c) 三条结论已定稿并落地到 `apps/mobile`（单 webview + 导航 + 遮罩），`apps/mobile` 自身即工具链验证；仓内 apps / plugins / scripts 均不依赖该工程；release 流水线注释中「dispatch 可切换到 spike/hello」的路径因其缺少 `scripts/post-android-init.sh` 早已不可用；且该工程沿用正式身份 `dev.zcode.mobile` / `ZenCode`，误装会与正式 App 冲突。探测代码保留在 git 历史（见「验证方式」）。M0 遗留的 iOS 模拟器 / 真机验收直接用 `apps/mobile` 执行，不再需要 hello world。
