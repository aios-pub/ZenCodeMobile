# 07 — M6：发布工程与下线遗留壳

**What to build:** 正式应用身份、签名、版本与图标，产出可安装的 APK 与 TestFlight 构建，下线 `packages/android` 遗留壳。v1.0。

**Blocked by:** [05](./05-account-device-overview.md)、[06](./06-platform-capabilities.md)。

**Status:** in-progress（身份/签名/版本/图标/发版流水线已落地；TestFlight 等 Apple 账号、上游下线未做）

**Parent:** [手机远控 App（Tauri 2 壳）](./00-mobile-remote-shell.md)

## 任务

1. 身份核对：applicationId / iOS Bundle ID = `dev.zencode.mobile`、productName = `ZenCode` 已于 M1 创建时定稿（00 Comments 2027-01-01 确认），本里程碑只核对并补齐发布侧差异：图标复用桌面紫罗兰图标集（`4ae556e8`）、启动图与通知图标。
2. 版本：跟随根 `package.json` 的 `version`；`versionCode` 由 `major * 1_000_000 + minor * 1_000 + patch` 派生，写入构建脚本，避免手工维护。
3. 签名：本地 keystore 存放于仓库外，`key.properties` 加入 `.gitignore`；Android release 开启 minify 与 proguard；iOS 配置团队与证书。签名材料不进日志、不进文档。
4. 构建：本地 `tauri android build`（APK，必要时 AAB）与 `tauri ios build`（TestFlight）。CI 使用 `tauri-apps/tauri-action`，视 GitHub 连通性决定是否在本里程碑内落地；未落地则记录构建命令与耗时。
5. 下线遗留壳：功能对等后删除 `packages/android`；删除 `docs/mobile-remote-control-android.md`；清理文档与脚本中的引用。`docs/mobile-remote-control-app.md` 成为唯一事实文档。
6. 合规与说明：相机 / 通知权限用途说明；凭据仅存于设备 Keychain / Keystore、不上传的说明；隐私政策链接（如有）。仓库协议为 Apache-2.0（与上游一致，2027-01-01 已落 LICENSE 与 package.json 字段）；M6 需生成打包组件的第三方声明（Tauri / wry / React / Rust crates 等）附在产物或 Release 页。
7. 文档：`docs/mobile-remote-control-app.md` 补齐「构建与发布」章节；README 视情况增加下载入口（仅在产物可分发时）。
8. 应用内检查更新（2027-01-02 增补）：启动页手动触发 `check_update` 命令——GET GitHub Releases `releases/latest`，tag 与当前版本只比 `major.minor.patch` 数值；有更新时内联展示版本与 release 说明，下载直链只取**非 debug** 的 aarch64 APK asset（CI 在 Secrets 缺失时回退 debug 签名，与已装 release 签名冲突、装不上，宁给 release 页链接不给装不上的包），经系统浏览器下载后由用户手动安装。不做自动检查 / 自动下载 / 静默安装。R8：错误只透出状态码级别，响应体不进日志。

## 验收标准

- [ ] 签名 APK 在全新 Android 设备安装，完成添加账号、扫码直连、切换账号全流程。
- [ ] **release 变体（R8 开启）在模拟器冒烟**：远控页 chip 可见、`files/secure/vault.json` 密文落盘且私有目录无明文 vault.json、`mapping.txt` 中所有 `parseArgs` 参数类成员完整。（v0.7.14 及之前只在 debug 变体验证，R8 裁参数类导致 chip 缺失与加密静默失效漏到真机；规则见 AGENTS.md。）
- [ ] TestFlight 构建可安装并走通同样流程；或记录 Apple 开发者账号缺失为阻塞，不宣称完成。
- [ ] `pnpm typecheck`、`pnpm lint`、`pnpm architecture:check --changed`、`cargo clippy -- -D warnings`、`cargo test` 通过。
- [ ] `packages/android` 已删除；`docs/mobile-remote-control-android.md` 已删除；`git grep -n "packages/android" -- docs scripts` 无残留。
- [ ] `git status` 与提交内容不含 keystore、`key.properties`、证书或凭据。
- [ ] 与官方 ZCode App 同机安装，两者各自可打开自己的链接，无劫持。
- [ ] 版本号与桌面一致；升级安装（旧 versionCode → 新）保留保险箱与账号。
- [ ] 检查更新：发布高于当前版本的新 tag 后，启动页检查能识别并跳转下载 APK；当前已是最新时提示已是最新；断网 / GitHub 不可达时如实报错，不误报有更新。

## 验证方式

全新设备安装验收；升级安装用上一版本 APK 覆盖安装验证。

## 预估

3–4 人日。

## 进度记录（2027-01-01，任务 3 签名提前落地，版本 0.6.2-alpha）

- **触发**：用户真机覆盖安装 v0.6.1-alpha 失败（"软件包与现有软件包存在冲突/签名异常"）——debug 签名每次 CI 构建不同（runner 一次性调试密钥），同包名覆盖必然冲突。签名任务由 M6 提前。
- **实现**：正式 keystore 生成于仓库外（`/Volumes/PSSD/dev/tools/zencagemobile-signing/`，**密码在同目录 CREDENTIALS.txt，必须备份——丢失则 App 永远无法更新**）；`apps/mobile/scripts/patch-release-signing.py` 由 post-android-init 调用，向 gen 的 build.gradle.kts 注入读 `ZENCODE_KEYSTORE_FILE/PASSWORD/ALIAS/PASSWORD` 环境变量的 signingConfig；本地构建 export 四个环境变量。
- **CI**：GitHub Secrets（ZENCODE_KEYSTORE_BASE64/PASSWORD/ALIAS/PASSWORD）已设置；workflow Android job 在 Secrets 存在时构建 **release 签名 APK**（产物名无 -debug 后缀），缺失时退回 debug 签名（保底）。
- **本地验证**：签名 release APK 构建（9.4MB，release 优化）→ apksigner verify 证书 CN=ZenCode Mobile → 模拟器卸载后安装 + 启动正常。
- **迁移说明**：从 debug 包升级需**先卸载一次**（签名不同）；此后 v0.6.2-alpha 起所有版本固定签名，覆盖升级无忧。gen 注入坑：`tauri android build` 会将 gen 与 target/mobile 缓存同步（模板升级 targetSdk 35→37 时重置过 gen），patch 修复后需清 `src-tauri/target/mobile` 缓存重放；Kotlin `storeFile = file(storeFile)` 自赋值（val）编译错误已改 `storeFilePath`。

## 进度记录二（2027-01-02，任务 8 应用内检查更新已落地）

- **实现**：`apps/mobile/src-tauri/src/update_check.rs`（`check_update` async 命令，reqwest GET `releases/latest`，15s 超时；版本只比 `major.minor.patch`，解析失败不误报有更新；APK 直链排除 debug 产物与带 debug 字样的 asset）；启动页底部「检查更新」手动入口，结果内联展示，有更新给「下载新版本」按钮经系统浏览器下载（`openUrl`），无直链回退 release 页。ACL 三件套齐（invoke_handler / build.rs / default.json，仅启动页放行，远控页 capability 不变）。
- **门禁**：`cargo test` 29 通过（update_check 新增 4：版本解析、数值比较、APK 资产筛选、说明截断）、`cargo clippy -D warnings`、`tsc --noEmit`、`eslint` 均通过。
- **待真机**：验收项「发布高于当前版本的新 tag 后能识别并跳转下载」需下一次发版时执行，暂未勾选。

## Comments

- 2027-01-01：建立。`com.example.*` 不能上架 Google Play，applicationId 必须在本里程碑前确定。
