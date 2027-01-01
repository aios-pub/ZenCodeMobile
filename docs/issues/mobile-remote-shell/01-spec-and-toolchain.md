# 01 — M0：spec 与工具链

**What to build:** 把 [00](./00-mobile-remote-shell.md) 的产品规则落为正式 spec，搭好 Tauri 2 移动端构建环境，并用 hello world 验证 Android / iOS 两条构建链，书面回答 M1 需要的三个技术问题。

**Blocked by:** 无。

**Status:** ready-for-agent（00 经用户确认后）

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

- [ ] `docs/mobile-remote-control-app.md` 存在，含 owner 表、三张时序图、R1–R11、「环境与版本」与「已定稿决策」章节。
- [ ] `docs/mobile-remote-control-android.md` 已标注为遗留壳。
- [ ] hello world APK 在 Android 模拟器运行；hello world 在 iOS 模拟器运行；记录构建命令与耗时。
- [ ] 工具链版本（JDK、SDK、NDK、Rust、Tauri、wry、Xcode）与环境变量写入 spec；镜像是否启用有记录。
- [ ] Spike (a)(b)(c) 均有书面结论，M1 的 webview 结构与返回方式据此定稿。
- [ ] 真机安装路径打通：Android 真机 `adb devices` 可见并能安装 debug APK；iOS 真机用免费 provisioning 安装成功（或记录 Apple 账号缺失为阻塞）。

## 验证方式

构建产物以模拟器 / 真机实际启动为准，不以编译通过为准。Spike 结论必须附可复现的命令或最小代码片段。

## 预估

2 人日。

## Comments

- 2027-01-01：建立。
