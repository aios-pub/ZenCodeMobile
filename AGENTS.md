> [!NOTE]
> 面向执行代理的项目规则。上游 ZenCode 仓库位于 `../ZenCode`（本仓库刻意独立，避免上游同步冲突）。

## 定位

`ZenCodeMobile` 是 ZenCode 手机远控的独立壳工程：Tauri 2（Android + iOS）薄壳，承载上游托管的 `/remote/v4` 页面。产品规则、状态 owner、里程碑与验收标准以 `docs/issues/mobile-remote-shell/00-mobile-remote-shell.md` 为准（R1–R11）；行为改动前先更新对应 spec / issue 文档。

## 上游引用边界

- 远控页面契约、Relay V2、`/remote/v4` 路由、桌面二维码格式都是上游事实：以 `../ZenCode` 当前检出为准，不在本仓库复述或复制源码。
- 计划文档中出现的 `packages/...`、`docs/...` 路径默认指上游仓库；本仓库仅拥有 `apps/`（壳应用）、`spike/`（M0 验证）与自身 `docs/`。
- 上游 localStorage 键名（`zcodejwttoken`、`oauth:*`）是壳与页面之间的既定契约；上游变更时同步更新 `apps/*/src-tauri` 的槽位脚本生成器与对应单测。

## 工程与验证

- Node 版本随本机 Node 24；包管理用 pnpm；Rust 工具链走 `~/.cargo`（rsproxy 已配置）。构建环境变量统一由 `scripts/env.sh` 提供（JDK 17、ANDROID_HOME、NDK_HOME），不在文档中散落绝对路径。
- Rust 改动必须跑 `cargo test --manifest-path apps/<app>/src-tauri/Cargo.toml` 与 `cargo clippy -- -D warnings`；前端改动必须跑 `pnpm typecheck`、`pnpm lint`。真实结果如实报告，已有失败不写成通过。
- 真机验收项未执行时保持未勾选并标注原因，不以模拟器通过冒充真机结果。
- 修复 bug 时用中文注释说明原因和依据；发现设计缺陷先与用户对齐，不加兜底分支。
- 凭据（JWT、access token、keystore）不进日志、不进文档、不进提交。`key.properties` 与 keystore 必须在 `.gitignore` 内。
- 提交信息用英文、遵循 Conventional Commits（`feat/fix/docs/chore/ci/refactor(scope): summary`）；README 双语（英文主文档 + README.zh-CN.md），spec / issue 工作文档保持中文。

## 命令

| 用途 | 命令 |
| --- | --- |
| 环境变量 | `source scripts/env.sh` |
| 壳应用开发 | `pnpm --dir apps/mobile tauri dev`（按里程碑实际命令为准） |
| Rust 测试 | `pnpm test:rust` |
| 构建 | `pnpm build:android` / `pnpm build:ios`（M0 起逐步落地） |

命令以各 `package.json` 与 `Cargo.toml` 实际内容为准，不假定存在尚未创建的脚本。
