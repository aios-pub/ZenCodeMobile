# 06 — M5：平台能力（前台保活、deep link、后台恢复）

**What to build:** 把现有 Kotlin 前台服务移植为 Tauri Android 插件，接入 deep link，验证 iOS 后台恢复，并做可选的切换体验优化。

**Blocked by:** [04](./04-multi-account-vault.md)（deep link 的归属判定依赖 [05](./05-account-device-overview.md)）。

**Status:** in-progress（deep link/保活/返回键/启动页停保活已落地；真机矩阵待验）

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

## 进度记录二（2027-01-01，任务 3 deep link + 返回键 + 通知权限，版本 0.6.0-alpha，tag `v0.6.0-alpha`）

- **deep link**：`tauri-plugin-deep-link` 2.6.3。三个坑：① 配置结构是 domains 数组（`mobile: [{scheme:["zencode"], host:"remote"}]`、`desktop: []`），旧文档的 `mobile.schemes` 形状会解析失败；② Android intent filter **必须静态声明**（tauri.conf schemes 只生成 iOS CFBundleURLTypes），由 `post-android-init.sh` 向 gen manifest 的 MainActivity 注入（幂等）；③ 冷启动 API 是 `get_current()`（返回 `Option<Vec<Url>>`），运行时走 `on_open_url`。处理：`plan_for_raw` 归属判定（与扫码共用）→ Connect/Offline 切槽位直连，其余回启动页并 emit `deep-link-status`（前端 listen 显示引导文案）。
- **返回键**：根因是模板 `TauriActivity` 覆写 `handleBackNavigation = false`（覆盖了 WryActivity 的 webview-goBack 语义）。post-android-init 注入 `override val handleBackNavigation: Boolean = true` —— 远控页按返回 goBack 回启动页，启动页按返回 finish（Tauri 官方机制）。模拟器实测：back 后 App 存活且显示启动页。
- **通知运行时授权**：keepalive 插件新增 `request_notification_permission` 命令（@Permission 注解 + @PermissionCallback），前端首次保活前调用一次。模拟器验证：`pm grant` 后通知正常显示。
- **关键根因修复——保险箱路径缓存**：`app_data_dir()` 仅在命令上下文可用；deep link 处理线程里失败导致归属判定 Err 回启动页（三次 deep link 回启动页的最终根因）。改为 `VaultPath` managed 缓存 + Android 固定沙箱路径兜底 `/data/data/dev.zencode.mobile/vault.json`（appId 已定稿）。诊断手段：deep-link-status 持久化到 localStorage 供 CDP 读取。
- **模拟器验证（截图）**：热启动 deep link（正确转义 `&`——adb shell 会把未转义 `&` 截断 URL，此前两轮"失败"皆此因）→ Intent 送达运行实例 → 归属命中 fake-relay → 槽位应用（jwtSet=true）→ 直连导航带完整 sid/mid；返回键 → 启动页。
- **待真机（用户）**：真实相机扫码；deep link 真机（桌面二维码配合）；iOS 侧全部项。

## 进度记录（2027-01-01，任务 1–2 提前落地）

M1/M2 真机使用后用户要求"已建立的连接切后台不重连"，故任务 1（前台服务）+ 任务 2（生命周期接线）提前实现：

- 新插件 `plugins/mobile-keepalive`（Android，路径依赖）：Kotlin `KeepAlivePlugin`（命令 keepalive_start/stop + FLAG_KEEP_SCREEN_ON）+ `KeepAliveService`（dataSync 前台服务、低优先级常驻通知「ZenCode 远程控制运行中」，移植自旧原生壳）。插件 crate `#![cfg(mobile)]`（桌面 target 空库），manifest 经插件合并声明 FOREGROUND_SERVICE(_DATA_SYNC) 与 POST_NOTIFICATIONS。
- 接线：启动页三个入口在解析成功、导航进远控页**之前** `invoke("plugin:mobile-keepalive|keepalive_start")`（失败仅 console.warn 不阻断）；App 退出随进程回收，不显式 stop（通知由用户从系统侧清除或随服务销毁）。
- 模拟器验证：`__TAURI_INTERNALS__.invoke('plugin:mobile-keepalive|keepalive_start')` → "invoked-ok"；`dumpsys activity services` 显示 `.keepalive.KeepAliveService`（startForegroundCount=1）；授权 POST_NOTIFICATIONS 后通知栏出现保活通知（截图）。诊断提醒：模板应用无 `window.__TAURI__`，CDP 诊断走 `__TAURI_INTERNALS__.invoke`。
- 已知项：Android 13+ 通知运行时授权未实现（服务先行，通知可能被静默；真实设备建议在系统设置开启通知）——随任务 2 的"首次进入远控页申请"补齐。iOS 侧与真实后台时长（切后台 10 分钟回归验证）仍在真机阶段。

## Comments

- 2027-01-01：建立。前台服务只降低进程被回收概率，不改变业务事实源；恢复仍依赖页面 replayable 语义。

## 深链回启动页 scheme 修复（2027-01-01，版本 0.7.0-alpha，tag `v0.7.0-alpha`）

- **根因确认**：`handle_deep_link` else 分支（未命中/需重登/open_list）回启动页导航到 `tauri://localhost/`——这是 iOS 形式；Android WebView 的本地页 origin 是 `http://tauri.localhost/`。webview 在远控页收到无参深链时，导航到错误 scheme 被 WebView 当外部地址处理，落 chrome-error 页（即用户真机「扫码后打开失败」的另一半根因）。
- **修复**：平台条件常量 `LAUNCHER_HOME`（android → `http://tauri.localhost/`，其他 → `tauri://localhost/`），且已在启动页时跳过导航。
- **模拟器复现验证**：CDP 先把 webview 导到 `https://zcode.z.ai/remote/v4?app_version=4.2.0`（登录门禁页），再发无参深链 `zencode://remote` → webview 正确回到 `http://tauri.localhost/`（修复前此路径必现 chrome-error）。
- **诊断工具改进**：`/tmp/cdp/cdp.mjs` 增加 8s 硬超时（此前 `awaitPromise` 挂起会让整条验证链死等）；zsh 下 adb 变量不分词的坑（`$ADB` 整体被当命令名），脚本改用函数封装。

## 启动页停保活（2027-01-02，v0.7.8-alpha）

- 代码缺口补齐：`keepalive_stop` 此前从未被调用（回启动页通知与屏幕常亮残留）。mobile-keepalive 插件 Rust 侧改为保留 `PluginHandle` 并暴露 `stop(manager)`；壳 `on_page_load` 命中启动页 origin（Android `http://tauri.localhost` / iOS `tauri://localhost`）即停前台服务并清 `FLAG_KEEP_SCREEN_ON`。无句柄（iOS 未实现）时无操作。
- 待真机：远控页激活通知出现 → 返回启动页通知消失（06-24 前半）。

- **线程修正（2027-01-02，v0.7.9-alpha）**：v0.7.8 的「启动页停保活」实现在 on_page_load 主线程回调里同步调 run_mobile_plugin → 主线程死锁（即 v0.7.8 真机白屏根因，详见 04 记录）。修复：投独立线程执行 stop。

## 远控页悬浮「切换账号」chip（2027-01-02，v0.7.10-alpha）

- **背景（用户反馈）**：官方页面自带的「切换账号」弹窗语义为退出网页端当前账号再回登录页（上游行为，R1 不改）；用户需要无损切换入口直接可用。
- **实现**：KeepAlivePlugin 新增 `switcherShow/switcherHide`——在 activity decorView 上挂原生「⇄ 切换账号」chip（右下角，紫色实底，不进页面 DOM）。**可见性（v0.7.17 起）：只在「选择电脑」页显示**（见下「出现时机」）；回启动页时 hide（与停保活同线程策略，避开主线程死锁）。**点击语义（v0.7.16 起）**：经 `Channel` 回 Rust → 补拍 + 读保险箱 → `showAccountPicker` 在远控页上弹原生深色账号选择器（不导航）：账号行（当前标记 / 「需重新登录」徽章）+「＋ 添加账号」+「取消」。选中账号 → `start_connect`（与启动页命令共用：置 Apply → 应用槽位 → 该账号电脑列表）；添加账号 → `start_add_account`；取消 → 原地不动。单账号用户也因此被直接引导到「添加账号」。
- **已知权衡**：每次远控页加载会注册新 Channel（旧闭包留存，量级可忽略）；选择器是 Android 原生实现，iOS chip 与选择器随保活插件 iOS 侧一并做。
- **根因修正（2027-01-02，v0.7.15-alpha）**：v0.7.11 的 "no Creators" 修复只对 debug 有效——`SwitcherShowArgs`/`DebugToastArgs` 无 `@InvokeArg`，release 变体 R8 把无直接引用的无参构造/字段全部裁掉（mapping：`SwitcherShowArgs -> uk0:` 下无任何成员），`switcherShow` 第一行 `parseArgs` 即 reject → `chip-err` 又经同一坏掉的 `debugToast` → 全链路静默（真机 v0.7.13/14 "一个 toast 都没有"）。v0.7.12 的"中国区域路径"诊断为误判：登录在外部浏览器完成，WebView URL 始终是 `/remote/v4`。修复：`@InvokeArg`；chip 触发去掉域名启发式（非启动页 http/https 即显示），域名门槛只守卫凭据槽位操作；移除诊断 toast，保留 `chip-err`/`ka-stop-err` 错误 toast。本地 release 变体模拟器实证（2027-01-02）：修复前 logcat `Cannot construct instance of uk0 (no Creators)`、仅硬编码在 parseArgs 前的 `chip: show` 一闪、无 chip；修复后 mapping 四个参数类恢复原名且 `<init>`/字段完整，chip 可见、点击回启动页、启动页 chip 消失。
- **点击语义改为原地选择器（2027-01-02，v0.7.16-alpha）**：用户反馈 v0.7.15 的 chip 回到启动页后「没有提供选择账号的选项，打开远程控制默认是最后一次登录的账号」，期望「切账号 → 选电脑 → 直接使用」。改为点击 chip 原地弹原生账号选择器（见上「实现」）。新参数类 `AccountPickerArgs`（`accountsJson` 字符串 + `current`）遵循 `@InvokeArg` 规则；账号列表用 JSON 字符串传递，规避 plain Jackson 泛型反序列化在 R8 下的不确定性。
- **出现时机收窄到「选择电脑」页（2027-01-02，v0.7.17-alpha）**：用户反馈 chip 在其它页「会遮挡功能操作」（任务页右下角有控件）。上游 URL 契约（`webRemoteControlEntry.ts:214/279`）：「选择电脑」= `/remote/v4` 无 `sid`；选中电脑后 `history.replaceState` 写入 `sid/mid/name` 进任务页，返回时删掉——**SPA 切换不触发 `on_page_load`**。实现：`chip_visible_for(url)`（路径 `/remote/v4` 容忍尾斜杠且无 `sid`，单测覆盖）+ `sync_chip_visibility` 跟随 URL 的同步循环（每次远控页加载启动一代，代数防叠加；每 600ms 读 `webview.url()`——Android 走 JNI `WebView.getUrl()`，实证反映 replaceState，加/去 `sid` 后 1–2s 内 chip 显/隐；只在可见性变化时调插件；离开 zcode 页或 url() 连续超时 20 次退出）。登录门禁与「选择电脑」共用同一 URL，门禁页也显示（中部仅一个按钮，不遮挡；在门禁页切换已保存账号正是所需）。实证：release 变体（本地临时开 `devtools` 走 CDP 触发 `replaceState`）——加 `sid` 后 chip 消失、去掉后回来。
