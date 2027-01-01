# ZenCodeMobile

[English](README.md) | [简体中文](README.zh-CN.md)

ZenCode 手机远控独立壳工程：Tauri 2 薄壳（Android + iOS），承载上游托管的 `/remote/v4` 手机远控页面，提供扫码 / 粘贴 / deep link 直连、多账号保险箱与「账号 × 电脑」总览。

- 应用身份（2027-01-01 确认，统一 zencode）：applicationId / Bundle ID `dev.zencode.mobile`，产品名 `ZenCode`，deep link scheme `zencode://`。仓库目录与 GitHub 仓库同名 `ZenCodeMobile`，仅为代码托管命名。
- 产品规则与迭代计划：[docs/issues/mobile-remote-shell/00-mobile-remote-shell.md](./docs/issues/mobile-remote-shell/00-mobile-remote-shell.md)（中文工作文档）
- 上游 ZenCode 仓库：`../ZenCode`（本仓库独立存在，保持上游最小同步成本；跨仓库引用以本地相对链接标注）

## 布局

```text
docs/issues/mobile-remote-shell/  迭代计划（00 总览 + M0–M6）
apps/                             壳应用 ZenCode（`apps/mobile`）
spike/                            M0 工具链验证（hello world）
scripts/env.sh                    构建环境变量（JDK 17 / ANDROID_HOME / NDK_HOME）
```

## 环境要求

见 `scripts/env.sh` 注释与 M0 文档。简版：JDK 17、Android SDK（platform-tools / platforms / build-tools / NDK）、Rust（Android + iOS targets）、Xcode（iOS 侧）。

## 发版

推送 `v*` tag（或手动触发）——[`.github/workflows/release.yml`](.github/workflows/release.yml) 构建 Android aarch64 APK 与 iOS 模拟器 `.app`，并发布 GitHub Release。

提交信息用英文并遵循 [Conventional Commits](https://www.conventionalcommits.org/)。

## 开源协议

[Apache-2.0](./LICENSE)，与上游 ZenCode/ZCode 项目保持一致。打包组件的第三方声明在 M6 发版里程碑生成。
