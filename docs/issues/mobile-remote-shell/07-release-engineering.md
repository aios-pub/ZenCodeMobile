# 07 — M6：发布工程与下线遗留壳

**What to build:** 正式应用身份、签名、版本与图标，产出可安装的 APK 与 TestFlight 构建，下线 `packages/android` 遗留壳。v1.0。

**Blocked by:** [05](./05-account-device-overview.md)、[06](./06-platform-capabilities.md)。

**Status:** planned

**Parent:** [手机远控 App（Tauri 2 壳）](./00-mobile-remote-shell.md)

## 任务

1. 身份核对：applicationId / iOS Bundle ID = `dev.zencode.mobile`、productName = `ZenCode` 已于 M1 创建时定稿（00 Comments 2027-01-01 确认），本里程碑只核对并补齐发布侧差异：图标复用桌面紫罗兰图标集（`4ae556e8`）、启动图与通知图标。
2. 版本：跟随根 `package.json` 的 `version`；`versionCode` 由 `major * 1_000_000 + minor * 1_000 + patch` 派生，写入构建脚本，避免手工维护。
3. 签名：本地 keystore 存放于仓库外，`key.properties` 加入 `.gitignore`；Android release 开启 minify 与 proguard；iOS 配置团队与证书。签名材料不进日志、不进文档。
4. 构建：本地 `tauri android build`（APK，必要时 AAB）与 `tauri ios build`（TestFlight）。CI 使用 `tauri-apps/tauri-action`，视 GitHub 连通性决定是否在本里程碑内落地；未落地则记录构建命令与耗时。
5. 下线遗留壳：功能对等后删除 `packages/android`；删除 `docs/mobile-remote-control-android.md`；清理文档与脚本中的引用。`docs/mobile-remote-control-app.md` 成为唯一事实文档。
6. 合规与说明：相机 / 通知权限用途说明；凭据仅存于设备 Keychain / Keystore、不上传的说明；隐私政策链接（如有）。仓库协议为 Apache-2.0（与上游一致，2027-01-01 已落 LICENSE 与 package.json 字段）；M6 需生成打包组件的第三方声明（Tauri / wry / React / Rust crates 等）附在产物或 Release 页。
7. 文档：`docs/mobile-remote-control-app.md` 补齐「构建与发布」章节；README 视情况增加下载入口（仅在产物可分发时）。

## 验收标准

- [ ] 签名 APK 在全新 Android 设备安装，完成添加账号、扫码直连、切换账号全流程。
- [ ] TestFlight 构建可安装并走通同样流程；或记录 Apple 开发者账号缺失为阻塞，不宣称完成。
- [ ] `pnpm typecheck`、`pnpm lint`、`pnpm architecture:check --changed`、`cargo clippy -- -D warnings`、`cargo test` 通过。
- [ ] `packages/android` 已删除；`docs/mobile-remote-control-android.md` 已删除；`git grep -n "packages/android" -- docs scripts` 无残留。
- [ ] `git status` 与提交内容不含 keystore、`key.properties`、证书或凭据。
- [ ] 与官方 ZCode App 同机安装，两者各自可打开自己的链接，无劫持。
- [ ] 版本号与桌面一致；升级安装（旧 versionCode → 新）保留保险箱与账号。

## 验证方式

全新设备安装验收；升级安装用上一版本 APK 覆盖安装验证。

## 预估

3–4 人日。

## Comments

- 2027-01-01：建立。`com.example.*` 不能上架 Google Play，applicationId 必须在本里程碑前确定。
