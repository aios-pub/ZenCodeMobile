#!/usr/bin/env bash
# `tauri android init` 每次都会重新生成 gen/，两个已知偏差在此统一修正（init 后、build 前运行）：
# 1. 启动图标：init 不会采用 `tauri icon` 生成的 mipmap，把 icons/android 覆盖进 gen res。
# 2. 避让系统栏：模板 MainActivity 显式调用 enableEdgeToEdge()，WebView 内容会顶进状态栏
#    （时钟压住远控页顶栏）。官方页面为浏览器设计、无法自行避让，壳内移除该调用，
#    恢复"系统栏不与内容重叠"的常规行为。M5 若做 insets-aware 再评估重新启用。
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SRC="$ROOT/src-tauri/icons/android"
GEN="$ROOT/src-tauri/gen/android"

if [ ! -d "$SRC" ]; then
  echo "icons source missing: $SRC (run 'pnpm exec tauri icon <png>' first)" >&2
  exit 1
fi
if [ ! -d "$GEN" ]; then
  echo "gen missing: $GEN (run 'pnpm exec tauri android init' first)" >&2
  exit 1
fi

# --- 1) 启动图标 ---
DST="$GEN/app/src/main/res"
count=0
for dir in "$SRC"/mipmap-*dpi; do
  [ -d "$dir" ] || continue
  name="$(basename "$dir")"
  mkdir -p "$DST/$name"
  for f in "$dir"/ic_launcher*.png; do
    [ -f "$f" ] || continue
    cp "$f" "$DST/$name/"
    count=$((count + 1))
  done
done
echo "synced $count launcher icon files"

# --- 2) 移除 enableEdgeToEdge（模板行为，导致状态栏遮挡内容）---
# 用 perl 而非 sed -i：macOS 与 GNU/Linux 的 sed -i 语法不兼容（CI runner 是 GNU sed）。
MAIN="$GEN/app/src/main/java/dev/zencode/mobile/MainActivity.kt"
if grep -q 'enableEdgeToEdge' "$MAIN"; then
  perl -i -ne 'print unless /enableEdgeToEdge\(\)/' "$MAIN"
  perl -i -ne 'print unless /^import androidx\.activity\.enableEdgeToEdge/' "$MAIN"
  echo "removed enableEdgeToEdge() from MainActivity"
else
  echo "MainActivity already without enableEdgeToEdge"
fi
