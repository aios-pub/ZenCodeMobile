#!/usr/bin/env bash
# tauri android init 不会采用 `tauri icon` 生成的 Android 启动图标（gen 里始终是脚手架默认）。
# 在 `tauri android init` 之后、`tauri android build` 之前运行本脚本，
# 把 src-tauri/icons/android/mipmap-*/ic_launcher*.png 覆盖到 gen 的 res 里。
# 只拷 PNG：gen 没有 mipmap-anydpi-v26，启动器直接用 mipmap PNG，全 API 级别生效。
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SRC="$ROOT/src-tauri/icons/android"
DST="$ROOT/src-tauri/gen/android/app/src/main/res"

if [ ! -d "$SRC" ]; then
  echo "icons source missing: $SRC (run 'pnpm exec tauri icon <png>' first)" >&2
  exit 1
fi
if [ ! -d "$DST" ]; then
  echo "gen res missing: $DST (run 'pnpm exec tauri android init' first)" >&2
  exit 1
fi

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
echo "synced $count launcher icon files into gen res"
