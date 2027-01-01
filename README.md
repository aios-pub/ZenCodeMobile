# ZenCodeMobile

[English](README.md) | [简体中文](README.zh-CN.md)

Standalone mobile shell for ZenCode phone remote control: a thin Tauri 2 app (Android + iOS) that hosts the upstream-hosted `/remote/v4` page, and adds QR / paste / deep-link direct connect, a multi-account credential vault, and an account × computer overview.

- App identity (unified on zencode, confirmed 2027-01-01): applicationId / Bundle ID `dev.zencode.mobile`, product name `ZenCode`, deep-link scheme `zencode://`. The repo directory matches the GitHub repo name `ZenCodeMobile` (hosting name only).
- Product rules & iteration plan: [docs/issues/mobile-remote-shell/00-mobile-remote-shell.md](./docs/issues/mobile-remote-shell/00-mobile-remote-shell.md) (Chinese, working documents)
- Upstream ZenCode repo: `../ZenCode` on this machine (kept separate to minimize upstream sync cost; cross-repo references use local relative links)

## Layout

```text
docs/issues/mobile-remote-shell/  iteration plan (00 overview + M0–M6)
apps/                             the shell app (`apps/mobile`, ZenCode)
spike/                            M0 toolchain validation (hello world)
scripts/env.sh                    build env vars (JDK 17 / ANDROID_HOME / NDK_HOME)
```

## Requirements

See `scripts/env.sh` comments and the M0 doc. Short version: JDK 17, Android SDK (platform-tools / platforms / build-tools / NDK), Rust (Android + iOS targets), Xcode (iOS side).

## Release

Push a `v*` tag (or dispatch manually) — [`.github/workflows/release.yml`](.github/workflows/release.yml) builds an Android aarch64 APK and an iOS simulator `.app`, then publishes a GitHub Release.

Commits follow [Conventional Commits](https://www.conventionalcommits.org/) in English.

## License

[Apache-2.0](./LICENSE), consistent with the upstream ZenCode/ZCode project. Third-party notices for bundled components are generated at the M6 release milestone.

