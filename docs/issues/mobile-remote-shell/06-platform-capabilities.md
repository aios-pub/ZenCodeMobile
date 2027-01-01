# 06 — M5：平台能力（前台保活、deep link、后台恢复）

**What to build:** 把现有 Kotlin 前台服务移植为 Tauri Android 插件，接入 deep link，验证 iOS 后台恢复，并做可选的切换体验优化。

**Blocked by:** [04](./04-multi-account-vault.md)（deep link 的归属判定依赖 [05](./05-account-device-overview.md)）。

**Status:** planned

**Parent:** [手机远控 App（Tauri 2 壳）](./00-mobile-remote-shell.md)

## 任务

1. Android 前台服务插件 `mobile-keepalive`（Tauri Android 插件，Kotlin）：移植 `packages/android/app/src/main/java/com/example/zcode_mobile/remote/RemoteControlKeepAliveService.kt` —— 前台服务（`dataSync` 类型）、通知渠道、常驻低优先级通知、点击通知回到 App、`FLAG_KEEP_SCREEN_ON`。Rust 命令 `keepalive_start / keepalive_stop`。
2. 生命周期接线：进入远控页 `start`，回到启动页 `stop`；App 退出时 `stop`；Android 14+ 声明前台服务类型与 `FOREGROUND_SERVICE_DATA_SYNC` 权限；通知权限（Android 13+）在首次进入远控页申请。
3. deep link：官方 deep-link 插件，只注册自有 scheme `zencode://remote`；收到的 URL 走 `resolve_remote_intent` 与归属判定，再直连。不使用 Universal Links / App Links（需在 `zcode.z.ai` 放关联文件，不受本仓库控制）。
4. iOS 后台行为验证：锁屏 / 切后台 / 回前台的恢复依赖官方页面 `web-remote-replayable`；记录实际后台存活时长与恢复耗时。若存活时间不可接受，评估 `beginBackgroundTask` 小插件（可选，不承诺）。
5. 可选优化（时间允许时）：
   - 无感槽位切换：用 initialization script 在页面脚本执行前写入槽位，减少一次导航与首屏登录门禁。
   - 系统分享入口：share-intent 插件接收「复制链接」分享，走同一 resolver。
6. 权限文案：相机、通知的用途说明 zh-CN / en-US。

## 验收标准

- [ ] Android：远控页激活时出现常驻通知、屏幕常亮；回到启动页后通知消失；App 退出后无残留前台服务（`adb shell dumpsys activity services` 查证）。
- [ ] Android 切后台 10 分钟再回来：页面恢复并同步到最新状态，桌面任务不受影响。
- [ ] iOS 锁屏 5 分钟再回来：同上；实际后台存活时间与恢复耗时记入「验收记录」。
- [ ] `adb shell am start -a android.intent.action.VIEW -d "zencode://remote?app_version=4.2.0&sid=…&mid=…&name=…"` → 走归属判定并直连；未登录账号的链接按 05 的提示流程处理。
- [ ] 与官方 ZCode App 同机安装：点击 `https://zcode.z.ai/remote/v4?…` 链接时不弹出包含本 App 的选择器（未注册 https intent filter）。
- [ ] 通知权限拒绝 → 远控页仍可用，仅无保活通知，并有一次性说明。
- [ ] 卸载重装后无残留通知渠道与服务。
- [ ] `cargo clippy -- -D warnings`、`cargo test`、`pnpm lint`、`pnpm typecheck` 通过。

## 验证方式

真机验收为主。后台恢复用真实桌面任务验证（任务在后台期间继续产生输出，回前台后内容完整）。

## 预估

4–6 人日（含可选项上限）。

## 进度记录（2027-01-01，任务 1–2 提前落地）

M1/M2 真机使用后用户要求"已建立的连接切后台不重连"，故任务 1（前台服务）+ 任务 2（生命周期接线）提前实现：

- 新插件 `plugins/mobile-keepalive`（Android，路径依赖）：Kotlin `KeepAlivePlugin`（命令 keepalive_start/stop + FLAG_KEEP_SCREEN_ON）+ `KeepAliveService`（dataSync 前台服务、低优先级常驻通知「ZenCode 远程控制运行中」，移植自旧原生壳）。插件 crate `#![cfg(mobile)]`（桌面 target 空库），manifest 经插件合并声明 FOREGROUND_SERVICE(_DATA_SYNC) 与 POST_NOTIFICATIONS。
- 接线：启动页三个入口在解析成功、导航进远控页**之前** `invoke("plugin:mobile-keepalive|keepalive_start")`（失败仅 console.warn 不阻断）；App 退出随进程回收，不显式 stop（通知由用户从系统侧清除或随服务销毁）。
- 模拟器验证：`__TAURI_INTERNALS__.invoke('plugin:mobile-keepalive|keepalive_start')` → "invoked-ok"；`dumpsys activity services` 显示 `.keepalive.KeepAliveService`（startForegroundCount=1）；授权 POST_NOTIFICATIONS 后通知栏出现保活通知（截图）。诊断提醒：模板应用无 `window.__TAURI__`，CDP 诊断走 `__TAURI_INTERNALS__.invoke`。
- 已知项：Android 13+ 通知运行时授权未实现（服务先行，通知可能被静默；真实设备建议在系统设置开启通知）——随任务 2 的"首次进入远控页申请"补齐。iOS 侧与真实后台时长（切后台 10 分钟回归验证）仍在真机阶段。

## Comments

- 2027-01-01：建立。前台服务只降低进程被回收概率，不改变业务事实源；恢复仍依赖页面 replayable 语义。
