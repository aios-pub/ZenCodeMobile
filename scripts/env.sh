#!/bin/zsh
# ZenCodeMobile 构建环境。用途：source scripts/env.sh 后再执行 tauri / gradle 命令。
# 本文件是工具链位置的唯一事实来源（M0 文档 §工具链）；路径安装时可能调整，以本文件为准。

# JDK 17（Temurin 17.0.21+2，tuna 镜像解压安装；AGP 9.x / Tauri Android 均要求 17+）
export JAVA_HOME="/Volumes/PSSD/dev/tools/jdk-17.0.21.1+2/Contents/Home"
export PATH="$JAVA_HOME/bin:$PATH"

# Android SDK（cmdline-tools 11076708 + sdkmanager 安装）
export ANDROID_HOME="/Volumes/PSSD/dev/android-sdk"
export ANDROID_SDK_ROOT="$ANDROID_HOME"
export PATH="$ANDROID_HOME/platform-tools:$ANDROID_HOME/cmdline-tools/latest/bin:$PATH"

# Android NDK（Tauri / cargo-mobile2 要求 NDK_HOME；版本见 M0 验收记录）
export ANDROID_NDK_HOME="$ANDROID_HOME/ndk/28.2.13676358"
export NDK_HOME="$ANDROID_NDK_HOME"

# Rust iOS targets：rustup 已装 aarch64-apple-ios / aarch64-apple-ios-sim / x86_64-apple-ios（无环境变量需求）

# Rust android target 交叉编译（cargo clippy/check --target aarch64-linux-android）：
# ring 等需要显式 CC/AR（NDK wrapper 带 API 后缀；minSdk 24）。`tauri android build` 会自行设置，无需本变量。
export NDK_TOOLCHAIN_BIN="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/darwin-x86_64/bin"
export CC_aarch64_linux_android="$NDK_TOOLCHAIN_BIN/aarch64-linux-android24-clang"
export AR_aarch64_linux_android="$NDK_TOOLCHAIN_BIN/llvm-ar"


# Homebrew 瓶子镜像（tuna）：tauri ios init 会内部调用 brew 安装 xcodegen / libimobiledevice，
# 默认走 ghcr.io，本机不可达/极慢；source 本文件后即走镜像。
export HOMEBREW_BOTTLE_DOMAIN="https://mirrors.tuna.tsinghua.edu.cn/homebrew-bottles"
export HOMEBREW_API_DOMAIN="https://mirrors.tuna.tsinghua.edu.cn/homebrew-bottles/api"

# rustup 镜像（rsproxy）：rustup target add 走 static.rust-lang.org 在本机极慢，需要时手动 export
# RUSTUP_DIST_SERVER=https://rsproxy.cn

