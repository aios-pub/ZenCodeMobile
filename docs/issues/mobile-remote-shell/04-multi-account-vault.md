# 04 — M3：多账号保险箱与凭据槽位

**What to build:** Rust 保险箱保存多个账号的完整登录快照；页面登录后自动捕获，切换账号时把快照写回远控 origin 的 localStorage（槽位），官方页面无感使用。

**Blocked by:** [02](./02-minimal-shell-login.md)。

**Status:** planned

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
