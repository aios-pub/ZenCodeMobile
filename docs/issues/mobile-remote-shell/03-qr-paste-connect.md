# 03 — M2：扫码 / 粘贴直连

**What to build:** 接入官方 barcode-scanner 插件，扫码、粘贴、（后续）deep link 统一走 `resolve_remote_intent`，在单账号下实现「扫桌面二维码 → 直连那台电脑」。与 M1 合为 v0.1。

**Blocked by:** [02](./02-minimal-shell-login.md)。

**Status:** in-progress（真机扫码直连主干已通 2027-01-01；验收矩阵其余项待验）

**Parent:** [手机远控 App（Tauri 2 壳）](./00-mobile-remote-shell.md)

## 任务

1. 插件与权限：`tauri-plugin-barcode-scanner`，仅识别 QR Code；iOS `NSCameraUsageDescription`、Android `CAMERA`；权限被拒时给出到系统设置引导，不闪退。
2. 入口解析（Rust，`remote_intent.rs`）：`resolve_remote_intent(raw) -> Result<RemoteIntent, IntentError>`。
   - 接受 `https://zcode.z.ai/remote/v4`，query 只保留 `app_version / sid / mid / name`，其余剥离；缺 `sid` 返回 `OpenRemote`，否则返回 `DirectConnect(RemoteTarget)`。
   - 接受 `zencode://remote?…`，映射到 `https://zcode.z.ai/remote/v4?…`（同样保留四个参数）。
   - 拒绝：`/remote`、`/remote/v3`、`/cn/remote`、非 https、其他 host、空内容。错误区分「不是远控链接」与「旧版链接」两类文案。
   - debug 构建额外放行 `http://localhost|127.0.0.1|10.0.2.2|192.168.*|10.*|172.16–31.*|.local` 的 `/remote/v4`，供 `pnpm dev:web-remote-control` 真机联调；release 不放行。
3. 扫码 UI：全屏取景、扫描成功即解析并导航；无效二维码留在取景页并提示；提供手动输入与粘贴的退路。
4. 粘贴入口：文本框 + 「打开」；与扫码走同一 resolver。不从剪贴板自动读取（R8）。
5. 直连：已登录 → 导航目标 URL（`app_version` 原样保留，R1 / R7）；未登录 → 导航后由官方页面登录门禁接续，登录完成自动回到目标电脑（官方已有行为）。
6. 归属不符：目标电脑属于其他账号时，官方页面会显示 `device-not-owned` 与「切换账号 / 选择其他设备」。M2 不处理，记录为 M4 前置。

## 验收标准

- [x] 桌面打开远控弹窗显示二维码 → 扫码 → 5 s 内进入该电脑任务首页（已登录态），无中间页。（2027-01-01 真机 v0.7.7-alpha，用户确认）
- [ ] 未登录态扫码 → 登录门禁 → 登录 → 自动回到扫码目标电脑。
- [ ] 普通网址、无关二维码 → 「这不是 ZenCode 远控链接」，不导航；`/remote`、`/remote/v3` 旧链接 → 「旧版链接，请在桌面端重新打开远控弹窗」。
- [ ] 二维码 URL 的 `app_version` 原样保留：用低于 / 等于 / 高于页面版本的 `app_version` 各测一次，壳不改写，页面版本守卫行为与浏览器一致。
- [ ] 粘贴同一链接与扫码结果一致。
- [ ] `zencode://remote?app_version=4.2.0&sid=…&mid=…&name=…` 解析结果与等价 https 链接一致（单元测试覆盖；真机 deep link 在 M5 验收）。
- [ ] 相机权限拒绝 → 引导文案，可改用粘贴。
- [ ] Rust 单测覆盖 resolver 全部分支（接受、映射、四类拒绝、debug 放行、参数剥离）。
- [ ] `adb logcat` 无二维码 URL 中的设备名全文（日志只记 `sid` 前 8 位）。

## 验证方式

真机扫码为主；resolver 用 `cargo test` 覆盖。`app_version` 三组用例需桌面端配合（或手改链接参数）。

## 预估

3–4 人日。

## 扫码引擎替换（2027-01-01，版本 0.6.1-alpha，tag `v0.6.1-alpha`）

- **真机反馈**：用户手机（无 GMS 服务）点扫码直接失败——官方插件 ML Kit 用 `play-services-mlkit-barcode-scanning`（Play Services 分发），无 GMS 设备必然不可用。
- **替换为自建 `plugins/mobile-scanner`**（zxing-android-embedded 4.3.0，纯本地解码 Maven Central，无 GMS 依赖）：Kotlin `MobileScannerPlugin`（scan 命令 + `request_camera_permission` 命令）+ **透明桥 Activity** 模式——插件构造发生在 Activity RESUMED 之后（无法注册 ActivityResultLauncher，官方 barcode-scanner 在此场景同样崩溃），桥 Activity 自身生命周期合法注册 launcher，结果经静态回调回传。相机权限走 Tauri 插件基类权限桥（`requestPermissionForAlias` + `@PermissionCallback`），扫码前显式申请，拒绝给引导文案。
- **模拟器验证**（截图）：撤销 CAMERA → 点扫码 → 系统权限弹窗出现；授权 → zxing 取景页打开（虚拟相机画面 + 扫描线）。scan 失败时 UI 透出真实错误详情（曾抓到 bridge activity 未声明 manifest 的错误并修复）。
- **待真机（用户）**：真实二维码扫码 → 归属判定 → 直连。iOS 扫码（AVFoundation）仍属 M5 真机阶段。

## Comments

- 2027-01-01：建立。v0.1 = M1 + M2。
- 2027-01-01 实现（版本 0.2.0，tag `v0.2.0-alpha`）：
  - 扫码：`tauri-plugin-barcode-scanner` 2.5.3（仅 QR Code），capability 放行 `allow-scan`/`allow-cancel`；插件 crate 是 `#![cfg(mobile)]`，注册行需 `#[cfg(mobile)]` 门控（桌面 target 是空库，`cargo check`/单测才不炸）。
  - 启动页三入口：扫码连接（主）、打开远程控制（设备列表）、粘贴链接（同一 resolver）；相机权限拒绝 / 无相机时给出改用粘贴的引导文案。
  - 旧链接差异化：`LEGACY_REMOTE_URL`（`/remote`、`/remote/v3`、`/cn/remote`）与 `NOT_REMOTE_URL` 分开文案，resolver 单测 8 项全绿、clippy -D warnings 干净。
  - 模拟器验证（API 35，截图 + CDP 取证）：粘贴 `https://zcode.z.ai/remote/v4` → resolver 自动补 `app_version=4.2.0` → 壳内渲染登录门禁；模拟器无相机，`scan()` 失败路径正确显示「扫码失败，请重试或改用粘贴链接」。
  - 诊断技巧：键盘弹出后 WebView 视口重排（adjustResize），固定坐标 `input tap` 会点错元素——CDP 直接驱动 DOM 最可靠。
  - **待真机（用户）**：相机扫码 → 5s 直连目标电脑；未登录扫码 → 登录后自动回到目标；相机权限拒绝的系统引导。
  - **真机反馈修复（用户实测 v0.2.1-alpha 后报告状态栏遮挡页面顶栏）**：根因是模板 `MainActivity` 显式调用 `enableEdgeToEdge()`，WebView 内容顶进系统栏；上游页面为浏览器设计、无法自行避让（R1 不改页面），故在 `scripts/post-android-init.sh`（init 后、build 前运行，替代 sync-android-icons.sh）中移除该调用并同步覆盖启动图标，本地 + CI 双端生效。模拟器验证：状态栏独立、内容从其下方开始。成熟方案选择：WebView 壳由系统栏避让内容；M5 若做 insets-aware（重新 edge-to-edge + ViewCompat insets padding）需与上游页面能力一起评估，当前不做兜底。
  - 版本备注：00 里程碑表写的是 M2 → v0.1；实际 M1 提前占了 v0.1.0-alpha，M2 用 v0.2.0-alpha，语义递进不受影响。

## 自绘取景页与取消语义（2027-01-01，版本 0.7.0-alpha，tag `v0.7.0-alpha`）

- **真机反馈**：用户实测 v0.6.1-alpha 报告「扫码页样式不对」（zxing 默认取景页为英文原始样式）且「扫码后打开失败」。
- **自绘取景页**：`ScannerBridgeActivity` 改为自绘布局（`activity_scanner.xml`：深色 #16161A、顶栏「返回 / 扫码连接」、底部中文提示），解码/权限/生命周期仍由 zxing `CaptureManager` 托管；zxing 内置英文提示用 `barcodeView.setStatusText(...)` 替换为中文（去重）。主题从半透明改不透明深色背景。
- **edge-to-edge 防遮挡**：targetSdk 35+ 强制 edge-to-edge，取景页根布局 `fitsSystemWindows="true"` 消费系统栏 inset（模拟器截图确认顶栏位于状态栏下方，与主界面 v0.2.2 修复同因同源）。
- **取消语义泄漏修复**（模拟器 CDP 取证发现的真 bug）：点「返回」退出取景页时 scan promise 永远 pending——插件 sink 从不触发。修复：Activity `finish()` 时 `emitResult(null)` → `reject("cancelled")` → 前端识别 cancel 回空闲态（`emitResult` 清空 sink，成功路径二次调用为空操作）。实测序列：scan → 取景页打开 → 返回 → `rejected: cancelled` → 二次 scan 正常重开 → 再返回 → `rejected: cancelled`。
- **错误详情透出**：`errorCopy` 兜底文案附带错误码前 60 字符；扫码 plan `open_list` 分支补全（此前漏 case 落到 default）。
- **待真机（用户）**：真实二维码扫码全链路（识别 → 归属判定 → 直连）。

## 真机反馈修复：ACL 拒绝与错误乱码（2027-01-01，用户实测 v0.7.0-alpha）

- **现象**：粘贴 / 打开链接报「打开失败（Command resolve_remote_url not allowed by ACL）」；扫码报「扫码失败（[object Object]）」——两条入口链路全断。
- **ACL 根因**：`resolve_remote_url` 只完成了三件套之一（`invoke_handler` 注册），`build.rs` 的 `AppManifest::commands` 与 `capabilities/default.json` 均缺失 → `allow-resolve-remote-url` 权限未生成、未授予。这是 AGENTS.md「ACL 三件套」第 4 次踩坑；已在 `build.rs` 命令清单处加注释标注。注意 `plan_scan_target` 内部调用 resolver 不受 ACL 影响（Rust 内部调用），受影响的是前端直接 invoke 的路径：粘贴打开、无 sid 的 `open_list`、扫码无账号时的解析。
- **错误乱码根因**：app 命令 reject 字符串，Android 插件（Kotlin `Invoke.reject`）reject 的是 `{ code, message }` 对象，前端一律 `String(e)` → "[object Object]"，`includes("cancel")` 判断与 `scanErrorCopy` 的权限关键词匹配全部失效（取消扫码会被当成失败展示）。修复：`App.tsx` 新增 `errText()`（string / Error / {message|code} 对象 / JSON 兜底），所有用户可见错误路径统一走它。
- **扫码插件接线核查**：`gen/android/tauri.settings.gradle` 已含 `:tauri-plugin-mobile-scanner`（指向 `plugins/mobile-scanner/android`），权限 `mobile-scanner:default` 已授予——接线正常，扫码失败详情需真机复验后按 `errText` 透出的真实 code 定位。
- **门禁**：`cargo test` 20 通过；`cargo clippy -- -D warnings` 通过（build.rs 生成权限 + capability 校验随之验证）；`tsc --noEmit` 通过（仓库无 eslint 配置，lint 无可跑项）。
- **待真机（用户）**：粘贴 / 打开 / 扫码三条链路复验；若扫码仍失败，按新透出的错误码继续定位。

## 真机反馈修复：扫码后无响应的可观测化（2027-01-01，v0.7.2-alpha）

- **现象**：v0.7.1-alpha 真机扫码后 App 无任何反应（无错误、无导航）。
- **静态排查结论**：扫码链路各分支理论均有界——`fetch_devices` 每请求 10s 超时（relay_client.rs）、pick 归属逻辑有单测、插件接线正常；全部失败分支（unknown_account / reauth / relay 报错 / connect_device Err）都会落错误面板。**唯一静默路径是"导航从未发生"**：`connect_device` / `location.href` 之后若 webview 实际未跳转，启动页原地不动且无任何提示；另外扫码 promise 以空内容 resolve 时前端静默回 idle，同样表现为无响应。
- **修复（可观测化，不做兜底分支）**：
  - `ScanPlanView` 增加 `errors`（逐账号 relay 判定详情：display_name + 错误码 + 截断详情，无凭据内容符合 R8）；unknown_account / reauth 文案附带详情，下次复现即可定位是哪个账号、哪类失败。
  - `App.tsx` 导航看门狗：`connect_device` / `add_account` / `connect_account` 返回后与 `location.href` 赋值后布防 8s 定时器——导航成功则 JS 上下文随页面销毁、定时器自然消失；定时器触发即证明"导航从未发生"，显式报「页面没有跳转」。
  - 扫码空内容从静默 idle 改为显式错误；归属判定阶段独立文案「正在判定账号归属…」与「正在打开远程控制…」区分。
- **门禁**：`cargo test` 20 通过；`clippy -D warnings` 通过；`tsc --noEmit` 通过。
- **待真机（用户）**：重扫码复验。结果分派：报「页面没有跳转」→ Rust 导航未生效（查 wry navigate）；报归属详情 → 按具体账号/错误码继续；取景页不关闭 → zxing 解码问题（另查相机兼容）。

## 真机反馈修复：扫码后回到启动页（无错误面板）的分叉探针（2027-01-01，v0.7.3-alpha）

- **现象**：v0.7.2-alpha 真机扫码后直接回启动页，无任何错误面板。
- **推断**：v0.7.2 已让 unknown/reauth/relay 错误/导航未发生全部可见，仍静默回首页 → 只剩两条静默出口：①取消分支（`reject("cancelled")` → 静默 idle）——但用户并未按返回；②**解码从未触发**，取景页关闭后 JS 什么都没收到（此前 `!scanned?.content` 静默 idle 已在 0.7.2 可见化，若走到这说明 resolve 本身没到 JS）。
- **修复（探针，R8 安全：sid 前 8 位、无 name/token）**：
  - `ScannerBridgeActivity`：`barcodeResult` 触发时 Toast「已识别二维码」——解码触发的可见证据。
  - `App.tsx`：扫码 resolve 后状态文案「已识别，正在处理…」+ 启动页常驻脚注 `lastScan`（已取消 / 已识别（host+path+sid 前缀） / 归属判定 = status+errors），`console.log("[scan] …")` 同步进 logcat（CDP 不可用的 release 包的日志通道）。
- **真机结果分派表**：见脚注文案——「已取消」= cancel 分支被意外触发（查插件 reject 路径）；无脚注更新 = resolve 没到 JS（查 paused WebView 的 evaluateJavascript）；「已识别 + 归属判定 = …」按 errors 继续；Toast 从未出现 = zxing 解码问题（查该机型 Camera1 兼容）。
- **门禁**：`tsc --noEmit` 通过（本轮无 Rust 改动）。
- **待真机（用户）**：重扫码并回报脚注文案与是否见过「已识别二维码」Toast。

## 真机定位修复：zxing Camera1 取景层不出帧 → CameraX 重写（2027-01-01，v0.7.4-alpha）

- **探针结论（v0.7.3-alpha，用户实测回报）**：脚注 =「上次扫码：已取消」（用户按返回退出，promise 正确落定）、**无「已识别二维码」Toast** → `barcodeResult` 从未触发。预览可见但解码不来 = zxing-android-embedded 4.3.0 的 **Camera1 取景层**在该机型不出帧/不回调（4.x 仍走已废弃的 `android.hardware.Camera`）。
- **修复**：`ScannerBridgeActivity` 重写为 **CameraX 供帧 + zxing core 本地解码**（`MultiFormatReader`，仅 QR + TRY_HARDER，仍无 GMS 依赖、国产设备兼容）。gradle 依赖由 `com.journeyapps:zxing-android-embedded:4.3.0` 换为 CameraX 1.4.2 四件套 + `com.google.zxing:core:3.5.3`；取景页布局 `DecoratedBarcodeView` → `PreviewView` + 底部状态文案；activity 锁定竖屏。插件契约不变（resolve `{content}` / reject `cancelled` / `camera-permission-required`），前端零改动。
- **实现要点**：`STRATEGY_KEEP_ONLY_LATEST` 单帧分析；Y 平面按 rowStride/pixelStride 兼容拷贝；按 `rotationDegrees` 摆正 + 90° 兜底重试；`decodeWithState` 后 `reset()`；识别单次闸 + Toast 证据保留；相机启动失败在页面可见（不静默）。
- **门禁**：本轮无 Rust/TS 改动；Kotlin 由 CI release 构建编译验证（本会话 TCC 无法本地跑 gradle）。
- **待真机（用户）**：重扫码——预期 Toast「已识别二维码」→「已识别，正在处理…」→ 归属判定/直连。
- **CI 编译修正（v0.7.4-alpha 首次构建失败，未发版）**：zxing API 记忆偏差三处——插件残留 journeyapps import；`rotate()` 实为 `rotateCounterClockwise()`（按 rotationDegrees 折算逆时针圈数 + 一次兜底）；`BinaryBitmap` 构造参数是 `Binarizer`（经 `HybridBinarizer` 包亮度源）。tag 未产生 release，修正后重打同名 tag。

## CameraX 预览正常但解码无产出（2027-01-01，v0.7.5-alpha）

- **现象（v0.7.4-alpha 真机截图）**：取景页渲染完全正常（CameraX 预览清晰、QR 大占比入画），但始终无 Toast、无回调——分析帧在跑、解码无产出且完全静默（每帧异常被 catch 成 null）。
- **修复（防御 + 可见化）**：① `yPlane` 读取前 `buf.rewind()`（复用缓冲的 position 不保证为 0，错位数据会导致每帧构造/解码异常）；② 分析流显式 `ResolutionStrategy(1280x720)`（默认 640x480 远距 QR 模块过小）；③ 帧计数与持续异常（类名 + message）直接显示在取景页状态栏——「已分析 N 帧 · 未识别」或「已分析 N 帧 · <异常>」，下一轮真机回报即得结论。
- **待真机（用户）**：重扫码并回报状态栏文案。

## 真机诊断命中：每帧旋转抛异常 → 去旋转（2027-01-01，v0.7.6-alpha）

- **v0.7.5-alpha 诊断回报（用户截图）**：状态栏显示「已分析 691 帧 · UnsupportedOperationException: This luminance source does not support rotation by 90 degrees.」——`PlanarYUVLuminanceSource` **不支持旋转**（基类直接抛异常），该设备 `rotationDegrees=90/270`，每帧在解码前抛异常，691 帧 0 次进入解码器。同时证明：rewind/分辨率/分析管线全部正常（帧数健康滚动）。
- **修复**：QR 三个定位图案天然支持任意 90° 朝向，**去掉帧旋转**，直接解码原始 Y 平面（同帧数据、同解码器）。取景页另补 280dp 圆角描边取景框（纯瞄准参考，解码与框位置无关——回答用户"没有取码框有影响吗"：不影响识别，只影响对准体验）。
- **待真机（用户）**：重扫码——预期 Toast →「已识别，正在处理…」→ 直连。

## 真机反馈修复：远控页顶进状态栏（2027-01-01，v0.7.7-alpha）

- **现象（用户截图，扫码链路已通、直连成功后的新反馈）**：远控页（桌面同款任务列表 UI）顶栏紧贴状态栏。
- **根因**：targetSdk 35+ **强制 edge-to-edge**——此前「移除模板 enableEdgeToEdge()」的方案只在模拟器/旧 targetSdk 上有效，真机上系统仍全屏布局，内容顶进系统栏（02 修订注记的「M5 若做 insets-aware 再评估」提前到来了）。
- **修复**：`post-android-init.sh` 新增 1.6 补丁——MainActivity `onCreate` 对窗口内容根视图（`android.R.id.content`）挂 `ViewCompat.setOnApplyWindowInsetsListener`，按 `systemBars()` inset 打四周 padding（前向兼容，不依赖已废弃的 opt-out 主题属性；启动页与远控页统一受益；Web 端 CSS `safe-area-inset` 随之归零，不会双重避让）。幂等锚点 `super.onCreate`，跨平台 python 写法。
- **待真机（用户）**：状态栏与内容分离、底部手势条不压内容。

## 真机验收确认（2027-01-01，v0.7.7-alpha，用户）

- 扫码直连全链路 ✓（识别 → Toast → 归属判定 → 直连远控页）；粘贴/打开链路 ✓。
- 状态栏避让 ✓（远控页顶栏与状态栏分离，v0.7.7 insets padding 生效）。
- 余项（未登录扫码回流、app_version 三组用例、旧链接文案）待真机矩阵。
