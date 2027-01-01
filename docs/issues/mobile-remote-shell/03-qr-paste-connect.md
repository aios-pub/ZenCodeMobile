# 03 — M2：扫码 / 粘贴直连

**What to build:** 接入官方 barcode-scanner 插件，扫码、粘贴、（后续）deep link 统一走 `resolve_remote_intent`，在单账号下实现「扫桌面二维码 → 直连那台电脑」。与 M1 合为 v0.1。

**Blocked by:** [02](./02-minimal-shell-login.md)。

**Status:** planned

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

- [ ] 桌面打开远控弹窗显示二维码 → 扫码 → 5 s 内进入该电脑任务首页（已登录态），无中间页。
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

## Comments

- 2027-01-01：建立。v0.1 = M1 + M2。
