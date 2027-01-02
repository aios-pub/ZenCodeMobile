# 04 — M3：多账号保险箱与凭据槽位

**What to build:** Rust 保险箱保存多个账号的完整登录快照；页面登录后自动捕获，切换账号时把快照写回远控 origin 的 localStorage（槽位），官方页面无感使用。

**Blocked by:** [02](./02-minimal-shell-login.md)。

**Status:** in-progress（保险箱+Keystore 加密已落地 2027-01-02；多账号真机矩阵待验）

**Parent:** [手机远控 App（Tauri 2 壳）](./00-mobile-remote-shell.md)

## 任务

1. Spike：安全存储选型。对比 `keyring` crate 在 iOS / Android 的支持与自写小插件（iOS Keychain / Android Keystore + EncryptedFile）；结论写入 spec「已定稿决策」。
2. 数据模型（Rust）：
   - `Account { id, provider, display_name, avatar_url, slot_snapshot, jwt_expires_at, added_at, last_used_at }`，`id = hash(user_id + provider)`。
   - `slot_snapshot: BTreeMap<String, String>`，键集合 = `zcodejwttoken` + 所有 `oauth:*`，剔除 `oauth_pending_logins`（R3）。
   - 凭据进保险箱；非敏感资料（昵称、头像、上次使用、最近设备）可进普通应用存储，二者分开。
3. 捕获：
   - 新增 capability `remote-vault-bridge`：`remote.urls = ["https://zcode.z.ai/remote/*"]`，只放行自定义命令 `vault_capture`。
   - Rust `on_page_load(finished)` 命中远控页时 `eval(capture_script)`；`capture_script` 读取槽位键集合并 `invoke("vault_capture", { keys })`。
   - Rust 对快照做哈希去重；有变化则解析 `jwt_expires_at`，按 `id` 写入保险箱并刷新账号列表。
4. 应用与清空：`apply_script(account)`、`clear_script`（生成器用 Rust，字符串全部 JSON 转义）。切换时序按 00 图 (2)：清空 → 导航 `/remote/v4` → `apply` → 导航目标 URL。全程遮罩（R2、02 第 7 项）。
5. 账号列表 UI（启动页）：头像 / 昵称 / 平台、上次使用时间、JWT 状态（有效 / 7 天内过期 / 需重新登录）；操作：添加账号、切换并打开、重新登录、移除（二次确认）。
6. 添加账号：清空槽位 → 导航 `/remote/v4` → 用户登录 → 捕获 → 新账号出现。
7. 重新登录：对目标账号清空槽位 → 导航远控页 → 登录 → 捕获结果按 `id` 覆盖原账号（同一账号）或新增（用户换了账号，需提示）。
8. 过期处理：保险箱按 `jwt_expires_at` 预判；页面内 401 导致页面清会话时，捕获到空快照 → 该账号标记「需重新登录」，不影响其他账号。
9. 日志与隐私（R8）：凭据不进日志；账号标识只记哈希前缀；`vault_capture` 不记录 payload。

## 验收标准

- [ ] 添加账号 A、B：各自登录后均出现在列表；杀进程重开仍在。
- [ ] 切换到 A → 页面显示 A 的电脑；切到 B → B 的电脑；无串号。切换后远控 origin 的 localStorage 槽位键只含当前账号。
- [ ] A 的 JWT 过期（用短期测试 JWT 或等待）→ 列表标记「需重新登录」→ 重登后恢复，B 不受影响。
- [ ] 在官方页面内用「切换账号」登录了 C → 壳自动捕获并新增 C，无需手动添加。
- [ ] 移除账号 B → 保险箱中 B 的条目删除（Keychain / Keystore 查证），下次列表无 B。
- [ ] 捕获去重：同一会话内多次 `on_page_load` 不重复写保险箱（计数或日志证明）。
- [ ] 远程页 capability 只能调用 `vault_capture`：在远控页 `eval(window.__TAURI__.core.invoke('vault_apply'))` 被拒绝。
- [ ] `adb logcat` 与 Xcode console 全程检索 JWT、access token 片段为零。
- [ ] Rust 单测：槽位键集合与剔除规则、脚本生成（转义、空值删除）、哈希去重、`jwt_expires_at` 解析与过期判定。
- [ ] `cargo clippy -- -D warnings`、`cargo test`、`pnpm lint`、`pnpm typecheck` 通过。

## 验证方式

真机双账号验收为主；脚本生成与去重用 `cargo test`。测试 JWT 可由 `packages/web/test` 现有夹具或本地签发工具生成，不使用真实账号长期凭据。

## 预估

5–7 人日。

## Comments

- 2027-01-01：建立。槽位为全量快照（R3）的原因：官方页面判定会话看 `oauth:browser_session` 或四个 legacy 键，手工挑键容易漏。
- 2027-01-01 核心实现（版本 0.4.0-alpha，tag `v0.4.0-alpha`）：
  - **实现**：Rust `src/vault.rs`（Account/Vault 模型、`app_data_dir/vault.json` 持久化、JWT sub/exp 解析、按 `sub|provider` FNV 去重、display_name 取 user_info）；启动页账号 UI（列表/当前徽章/过期徽章/添加/切换/移除）；导航状态机 `PendingNav`（Apply / LoginFresh 两相）挂 `on_page_load`：Apply → eval `apply_slot_script` + `location.replace` 二次导航；LoginFresh → eval `clear_slot_script` + replace 刷出登录门禁，并有界补拍捕获（3s/8s，非轮询）；常规加载 eval `capture_script`（自带 JWT 守卫）。远端 IPC：build.rs `AppManifest` 注册 `vault_capture`，capability `remote-vault-bridge` 仅放行 `https://zcode.z.ai/remote/*` 的 `allow-vault-capture`（R6）。15 单测 + clippy -D warnings 全绿。
  - **ACL 教训**：Tauri v2 的 app 命令必须显式进 capability（`vault_list` 首测被拒 "Command not found"）；InlinedPlugin 权限无 `app:` 前缀（裸 `allow-vault-capture`），下划线在标识符中连字符化。
  - **模拟器已验证**（截图 + CDP + 设备文件）：模拟登录 → `vault_capture` 入库（display_name 解析自 user_info）；杀进程重开账号行完整显示（含「当前」徽章）；`connect_account` 触发导航（splash 为证）。
  - **如实待验**：apply 槽位被页面接受需要真实登录会话（fake JWT 页面无限 loading，属预期），与真实 OAuth 捕获一并归入真机验收（用户）。已知偏差：凭据现存 app 私有目录（明文 JSON，沙箱内），**Keystore 加密为后续项**（R8 打折，04 验收勾选项保留未勾）；通知运行时申请同前。
  - 移除账号的槽位清理依赖下次 apply 全量覆盖（本机记录即时删除）。

## Keystore 加密落地（2027-01-02，v0.7.8-alpha；R8 收口）

- **选型结论（04 任务 1）**：`keyring` crate 无 Android 支持不可用；采用自写小插件 `plugins/mobile-secure-store`（AndroidKeyStore AES-256-GCM，密钥别名 `zencode_secure_vault`，不可导出）。vault.json 以 `[ivLen u16][iv][ciphertext]` 落盘 `filesDir/secure/`；Rust 保险箱经 `run_mobile_plugin` 直调 `secureRead/secureWrite`（不经 JS/ACL，凭据不经过前端；插件无 capability，JS 无法调用）。
- **迁移**：升级安装后首次加载发现无加密文件但有明文 legacy → 立即加密写并删明文（07-29 升级安装保留保险箱）；加密写失败回落明文（宁明文不丢凭据）。桌面/测试路径保持明文文件。
- **iOS（2027-01-02 补齐）**：密钥存钥匙串（Generic Password，`security-framework`，服务 `dev.zencode.mobile.securestore`），Rust 侧 `aes-gcm` AES-256-GCM 加解密、密文直接覆写 vault 路径（与 Android 密文容器格式一致：`[len u16][nonce][ct+tag]`）；钥匙串初始化失败回落明文（不阻断启动）。iOS 无 Swift 插件——纯 Rust `security-framework` 路线，模拟器包即可编译验证。
- **待真机**：升级安装（v0.7.7 → v0.7.8）后账号保留且私有目录无明文 vault.json；`adb shell run-as` 查证（debug 包）。
- **根因修正（2027-01-02，v0.7.15-alpha）**：`SecureReadArgs`/`SecureWriteArgs` 原为 `data class(val …)` 且无 `@InvokeArg`——纯 Jackson 缺无参构造，debug 与 release 下 `secureRead/secureWrite` **均** reject；`persist()` 按"宁明文不丢凭据"静默回落明文。**v0.7.8–v0.7.14 的 Keystore 加密实际从未生效**，vault.json 一直明文落在 app 私有目录（沙箱内、未进日志/提交，但不符 README 承诺）。修复：`@InvokeArg` + 无参构造 + `var` 字段（规则见 AGENTS.md）。升级影响：已装旧版设备私有目录有明文 vault.json，v0.7.15 首次 `load_store` 走既有迁移路径（无密文 → 读明文 → 加密写 → 删明文）自动收口，无需用户操作。模拟器实证（release 变体，2027-01-02）：root 植入明文 legacy 到 `/data/data/dev.zencode.mobile/vault.json`（Android 上 `app_data_dir()` 走不通，`vault_path` 实际落在这条 fallback 路径）→ 启动后明文已删除、`files/secure/vault.json` 生成（`000c` + 12B IV + 密文，311B）、启动页账号正常解密读回。

## 捕获契约修正：上游主会话改为 `oauth:browser_session` blob（2027-01-02，v0.7.17-alpha）

- **真机现象**：v0.7.16 的「切换账号」选择器显示"还没有保存的账号"，而页面明明已登录（设备列表可见）；每次"添加账号"都要重新授权，两个账号永远无法并存。
- **根因（对照上游 `packages/web/src/auth/browserOAuthCredentialRepo.ts`）**：上游 3.18+ 登录成功只把整份会话写进**单个 JSON blob `oauth:browser_session`**（`{version:1, provider, userInfo, zcodeJwtToken, revision}`），写独立 `zcodejwttoken` 的 `saveTokenSet` 在 `web/src` 已无任何调用。壳的 `capture_script` 以"存在独立 `zcodejwttoken`"为上报条件 → 永远不上报；`upsert_from_snapshot` 也只从 `zcodejwttoken` 取 token → 即便上报也 `NO_JWT`。**v0.7.8–v0.7.16 保险箱在当前上游页面上从未捕获成功过**（之前模拟器验证只用植入的旧布局 vault 文件，从未走真实登录后的捕获路径；04 验收项"自动捕获"一直未勾，正是漏在这里）。时序不是问题：回调页拿到 token 后 `location.replace(appReturnTo)` 是完整导航，回 `/remote/v4` 时 `on_page_load` 会触发。
- **修复**：`vault::session_material` 优先解析 blob（token / provider / userInfo.displayName），缺失或损坏时回落旧布局；`capture_script` 的上报条件改为 `zcodejwttoken` 或 `oauth:browser_session` 任一存在；`display_name_from` 识别 blob 内归一化的 `displayName`，并把 sub 截断改为按字符（原按字节切片对多字节 sub 会 panic）。账号 id 派生（`fnv1a(sub|provider)`）不变，新旧布局同一账号归并。另在 chip 点击时补拍一次（等 450ms 再读保险箱），覆盖"已登录但保险箱未捕获"的升级场景。单测 +4（blob 读取 / blob 优先于残留旧键 / 损坏 blob 回落 / 多字节安全）。
- **模拟器实证（debug + CDP，2027-01-02）**：清空保险箱 → 经 CDP 向真实 `zcode.z.ai` origin 写入符合上游形状的 blob → `location.reload()` → `files/secure/vault.json` 密文生成（577B）、无明文回落 → 点 chip 选择器显示"测试账号甲 · zai · 当前"。真实双账号登录→捕获→切换仍待真机（用户）。
- **待办**：真机验证"添加账号 B 后 A、B 并存，chip 选择器可切换"；04 验收项 1/2/4 据此勾选。

## 真机白屏修复：run_mobile_plugin 主线程死锁（2027-01-02，v0.7.9-alpha）

- **现象（v0.7.8-alpha 真机）**：安装后启动白屏。
- **根因（tauri 2.13.1 源码实证）**：`PluginHandle::run_mobile_plugin`（同步）把 JNI 调用投递到 Android 主线程（`run_on_android_context`）并阻塞 `rx.recv()`；而 tauri 的 on_page_load 回调与**同步命令**都在主线程执行。v0.7.8 新增的启动页停保活（on_page_load）、Apply 槽位（on_page_load）与 `vault_list` 等保险箱命令（同步命令 → secure_read）三处恰好全部命中 → 启动即死锁主线程 → 白屏。
- **修复**：on_page_load 两处投 `std::thread::spawn`（schedule_capture 同款模式）；触及 secure_read/write 的六个保险箱命令（vault_capture/list/remove、connect_account、add_account、connect_device）改 `async`（tauri async 命令跑线程池）。`resolve_remote_url` 不触及安全存储，保持同步。
- **规则沉淀**：AGENTS.md「run_mobile_plugin 主线程死锁」条目；本地 android-target clippy（env.sh CC/AR 已固化）可在推送前编译 app 层 mobile 代码。
