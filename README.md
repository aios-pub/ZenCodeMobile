# ZenCodeMobile

**Unofficial ZCode mobile remote-control client** — a thin Tauri 2 shell (Android + iOS) that hosts the official `/remote/v4` web page and adds the mobile superpowers it lacks: scan-to-connect, a multi-account credential vault, and a cross-account **accounts × computers** overview.

English | [简体中文](README.zh-CN.md)

> **Disclaimer**: community-built client, not affiliated with Z.AI / BigModel / ZCode. The remote-control page itself is the **official hosted one, unmodified** — the shell never repackages or caches it.

## Why this exists

- The official `/remote/v4` page is browser-oriented: background tabs get frozen by the OS, there is no app entry point, and the page holds **one credential at a time**.
- [aios-pub/zcode](https://github.com/aios-pub/zcode) ships a **`zencode` branch** that runs a second ZCode instance on the same computer — two accounts, one machine (e.g. work + personal). Controlling both setups from a phone requires multi-account support, and that is exactly what this client customizes for: **one phone, many accounts, many computers, one tap to the right one.**

## Features

- **Scan / paste / deep link direct connect** — desktop QR codes, pasted links, or `zencode://remote?...` deep links land you in the target computer's task home in seconds; ownership-aware scanning auto-switches to the account that owns the scanned computer.
- **Multi-account credential vault** — full credential-slot snapshots (`zcodejwttoken` + all `oauth:*` keys) captured from the hosted page and stored **encrypted at rest**: Android Keystore / iOS Keychain AES-256-GCM (legacy plaintext storage is migrated automatically on upgrade). Per-account expiry badges and isolated re-login — one expired account never affects the others.
- **Accounts × computers overview** — aggregated device list across all vaulted accounts (name / platform / online state); manual and foreground refresh only, never polling.
- **Android platform capabilities** — keep-alive foreground service (lowers background freeze probability), screen stays on during remote sessions, back key returns to the launcher, `zencode://` deep-link routing with per-account ownership judgment.
- **Unofficial, on purpose** — the hosted page is never modified or self-hosted (R1); the shell implements no RPC/bridge protocols (R11); one computer controlled at a time, exactly like the official page (R5).

## How it works

```text
┌─ Tauri 2 shell (this app) ────────────────────────────────────┐
│ Rust core                                                     │
│   credential vault (Keystore/Keychain AES-GCM at rest)        │
│   URL resolver: QR / paste / zencode:// → whitelisted URL     │
│   relay client: GET device list per account JWT → overview    │
│ Launcher page (local, React)                                  │
│   accounts · overview · scan · paste                          │
└──────────────┬────────────────────────────────────────────────┘
               │ navigate + credential-slot eval (per page load)
               ▼
   WebView: official https://zcode.z.ai/remote/v4 (unmodified)
     └─ login / device list / single-device bridge → relay → desktop
```

Product rules R1–R11, state ownership and the milestone plan live in the working docs (`docs/issues/mobile-remote-shell/`, Chinese).

## Layout

```text
docs/issues/mobile-remote-shell/  iteration plan (00 overview + M0–M6)
apps/                             the shell app (`apps/mobile`, ZenCode)
plugins/                          mobile-only Tauri plugins (scanner / keepalive / secure-store)
scripts/env.sh                    build env vars (JDK 17 / ANDROID_HOME / NDK_HOME)
```

- App identity (unified on zencode, confirmed 2027-01-01): applicationId / Bundle ID `dev.zencode.mobile`, product name `ZenCode`, deep-link scheme `zencode://`. The repo directory matches the GitHub repo name `ZenCodeMobile` (hosting name only).
- Upstream ZenCode repo: [aios-pub/zcode](https://github.com/aios-pub/zcode) — this client pairs with its **`zencode` dual-account branch**. Docs reference a local upstream checkout (`../ZenCode`) via relative links.

## Requirements

See `scripts/env.sh` comments and the M0 doc. Short version: JDK 17, Android SDK (platform-tools / platforms / build-tools / NDK), Rust (Android + iOS targets), Xcode (iOS side), Node 24 + pnpm.

## Build

Source `scripts/env.sh` first, then:

```sh
# dev
pnpm --dir apps/mobile tauri dev                # desktop dev shell
pnpm --dir apps/mobile tauri android dev        # device/emulator
pnpm --dir apps/mobile tauri ios dev            # simulator

# build (same commands with `build`)
pnpm --dir apps/mobile tauri android build --target aarch64
pnpm --dir apps/mobile tauri ios build --target aarch64-sim

# gates
pnpm --dir apps/mobile lint && pnpm --dir apps/mobile exec tsc --noEmit
cargo test  --manifest-path apps/mobile/src-tauri/Cargo.toml
cargo clippy --manifest-path apps/mobile/src-tauri/Cargo.toml -- -D warnings
```

After changing the app icon, re-run `pnpm exec tauri icon <png>` **and** `apps/mobile/scripts/normalize-android-icons.py` (generated launcher PNGs need geometry normalization for adaptive icons), then `apps/mobile/scripts/post-android-init.sh` re-syncs `gen/` after every `tauri android init`.

## Desktop builds (self-serve, not a project target)

The project's core is the **mobile** shell (Android + iOS). The codebase is a standard cross-platform Tauri app, so a desktop build is technically available out of the tree and is welcome to be built locally:

```sh
pnpm --dir apps/mobile tauri build        # macOS .app/.dmg on this machine; Windows/Linux analogous
```

Caveats: mobile-only capabilities (QR scanning, keep-alive foreground service, deep link) are compiled out on desktop; the desktop build is unsigned (Gatekeeper: right-click → Open on first launch); no desktop artifacts are published by this project's CI.

## Release

Push a `v*` tag (or dispatch manually) — [`.github/workflows/release.yml`](.github/workflows/release.yml) builds an Android aarch64 APK (release-signed via CI secrets) and an iOS simulator `.app`, then publishes a GitHub Release. iOS on-device install uses free provisioning via Xcode locally; TestFlight distribution would require an Apple Developer account (not a project goal right now).

Commits follow [Conventional Commits](https://www.conventionalcommits.org/) in English.

## Status

M0–M5 implemented (v0.7.x alphas, release-signed Android APKs published per tag); device acceptance matrix in progress; iOS simulator builds on CI, on-device iOS via free provisioning. Fine-grained checklists live in the milestone docs.

## License

[Apache-2.0](./LICENSE), consistent with the upstream ZenCode/ZCode project. Third-party notices for bundled components are generated at the M6 release milestone.
