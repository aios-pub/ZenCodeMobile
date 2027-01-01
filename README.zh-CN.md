# ZenCodeMobile

**ZCode 非官方手机远程控制客户端** —— Tauri 2 薄壳（Android + iOS），承载官方托管的 `/remote/v4` 远控页面，并补齐它在手机上缺失的能力：扫码直连、多账号凭据保险箱、跨账号的**「账号 × 电脑」总览**。

[English](README.md) | 简体中文

> **声明**：社区自建客户端，与 Z.AI / BigModel / ZCode 官方无隶属关系。远控页面本身是**官方托管的原版**——壳从不改写、打包或缓存它。

## 为什么做这个

- 官方 `/remote/v4` 页面为浏览器设计：后台标签页会被系统冻结、没有 App 入口，而且页面一次只持有**一份凭据**。
- [aios-pub/zcode](https://github.com/aios-pub/zcode) 提供 **`zencode` 分支**，可在同一台电脑上运行第二个 ZCode 实例——一台机器、两个账号（比如工作号 + 个人号）。用手机同时掌控这两套环境，需要多账号支持——这正是本客户端的定制场景：**一部手机，多账号、多台电脑，一键直达正确的那台。**

## 功能

- **扫码 / 粘贴 / deep link 直连** —— 桌面二维码、粘贴链接或 `zencode://remote?...` 直达目标电脑的任务首页；扫码带归属判定，自动切到拥有该电脑的账号。
- **多账号凭据保险箱** —— 从托管页捕获完整凭据槽位快照（`zcodejwttoken` + 全部 `oauth:*` 键），**静态加密存储**：Android Keystore / iOS Keychain AES-256-GCM（旧版明文存储在升级时自动迁移）。按账号的过期徽章与独立重登——一个账号过期不影响其他账号。
- **「账号 × 电脑」总览** —— 聚合所有已存账号的设备列表（名称 / 平台 / 在线状态）；仅手动与回前台刷新，绝不轮询。
- **Android 平台能力** —— 保活前台服务（降低后台被冻结概率）、远控期间屏幕常亮、返回键回启动页、`zencode://` deep link 按账号归属路由。
- **刻意保持非官方** —— 托管页面从不修改、不自托管（R1）；壳不实现 RPC/bridge 协议（R11）；一次只控制一台电脑，与官方页面一致（R5）。

## 工作原理

```text
┌─ Tauri 2 壳（本应用）───────────────────────────────────────┐
│ Rust core                                                   │
│   凭据保险箱（Keystore/Keychain AES-GCM 静态加密）           │
│   URL 解析：扫码 / 粘贴 / zencode:// → 白名单 URL            │
│   relay 客户端：按账号 JWT 拉设备列表 → 总览                 │
│ 启动页（本地，React）                                        │
│   账号 · 总览 · 扫码 · 粘贴                                  │
└──────────────┬──────────────────────────────────────────────┘
               │ 导航 + 凭据槽位 eval（按页面加载）
               ▼
   WebView：官方 https://zcode.z.ai/remote/v4（原版不改）
     └─ 登录 / 设备列表 / 单设备 bridge → relay → 电脑
```

产品规则 R1–R11、状态 owner 与里程碑计划在中文工作文档（`docs/issues/mobile-remote-shell/`）。

## 布局

```text
docs/issues/mobile-remote-shell/  迭代计划（00 总览 + M0–M6）
apps/                             壳应用 ZenCode（`apps/mobile`）
plugins/                          移动端专用 Tauri 插件（scanner / keepalive / secure-store）
scripts/env.sh                    构建环境变量（JDK 17 / ANDROID_HOME / NDK_HOME）
```

- 应用身份（2027-01-01 确认，统一 zencode）：applicationId / Bundle ID `dev.zencode.mobile`，产品名 `ZenCode`，deep link scheme `zencode://`。仓库目录与 GitHub 仓库同名 `ZenCodeMobile`，仅为代码托管命名。
- 上游 ZCode 仓库：[aios-pub/zcode](https://github.com/aios-pub/zcode) —— 本客户端配合其 **`zencode` 双账号分支**使用。文档中的上游文件引用指向本地检出（`../ZenCode`），以相对链接标注。

## 环境要求

见 `scripts/env.sh` 注释与 M0 文档。简版：JDK 17、Android SDK（platform-tools / platforms / build-tools / NDK）、Rust（Android + iOS targets）、Xcode（iOS 侧）、Node 24 + pnpm。

## 构建

先 `source scripts/env.sh`，然后：

```sh
# 开发
pnpm --dir apps/mobile tauri dev                # 桌面开发壳
pnpm --dir apps/mobile tauri android dev        # 真机/模拟器
pnpm --dir apps/mobile tauri ios dev            # iOS 模拟器

# 构建（开发命令换成 build）
pnpm --dir apps/mobile tauri android build --target aarch64
pnpm --dir apps/mobile tauri ios build --target aarch64-sim

# 门禁
pnpm --dir apps/mobile lint && pnpm --dir apps/mobile exec tsc --noEmit
cargo test  --manifest-path apps/mobile/src-tauri/Cargo.toml
cargo clippy --manifest-path apps/mobile/src-tauri/Cargo.toml -- -D warnings
```

更换应用图标后，需重跑 `pnpm exec tauri icon <png>` **和** `apps/mobile/scripts/normalize-android-icons.py`（生成的启动图标需要几何规范化以适配自适应图标），再以 `apps/mobile/scripts/post-android-init.sh` 在每次 `tauri android init` 后重新同步 `gen/`。

## 桌面版（可自行打包，非项目目标）

本项目核心是**手机端**壳（Android + iOS）。代码本身是标准跨平台 Tauri 应用，桌面包可自行在本地打包：

```sh
pnpm --dir apps/mobile tauri build        # 本机可得 macOS .app/.dmg；Windows/Linux 同理
```

注意：扫码 / 保活 / deep link 等移动端能力在桌面编译时不启用；桌面产物未签名（Gatekeeper 首次启动需右键 → 打开）；本项目 CI 不发布桌面产物。

## 发版

推送 `v*` tag（或手动触发）——[`.github/workflows/release.yml`](.github/workflows/release.yml) 构建 Android aarch64 APK（CI secrets release 签名）与 iOS 模拟器 `.app`，并发布 GitHub Release。iOS 真机自装走 Xcode 免费 provisioning；TestFlight 分发需要 Apple 开发者账号（当前非项目目标）。

提交信息用英文并遵循 [Conventional Commits](https://www.conventionalcommits.org/)。

## 当前状态

M0–M5 已实现（v0.7.x alpha，每个 tag 发布 release 签名 Android APK）；真机验收矩阵进行中；CI 出 iOS 模拟器包，iOS 真机走免费 provisioning。细粒度清单见里程碑文档。

## 开源协议

[Apache-2.0](./LICENSE)，与上游 ZenCode/ZCode 项目保持一致。打包组件的第三方声明在 M6 发版里程碑生成。
