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

# --- 1.4) release 签名注入（读 ZENCODE_KEYSTORE_* 环境变量；见 patch-release-signing.py 注释）
python3 "$(dirname "$0")/patch-release-signing.py" "$GEN/app/build.gradle.kts"

# --- 1.5) 返回键接管：TauriActivity 把 WryActivity.handleBackNavigation 关掉了，
# 模板行为导致按返回直接退出 App。打开后 = webview 可后退则 goBack（远控页 → 启动页），
# 不可后退（已在启动页）则 finish。
MAIN="$GEN/app/src/main/java/dev/zencode/mobile/MainActivity.kt"
if ! grep -q 'handleBackNavigation' "$MAIN"; then
  perl -i -pe 's/(class MainActivity : TauriActivity\(\) \{)/$1\n  override val handleBackNavigation: Boolean = true/' "$MAIN"
  echo "enabled handleBackNavigation in MainActivity"
else
  echo "handleBackNavigation already present"
fi

# --- 1.7) deep link intent-filter：tauri-plugin-deep-link 在 Android 需要静态声明
# （tauri.conf 的 schemes 仅生成 iOS CFBundleURLTypes）。host 限定 remote。
MANIFEST="$GEN/app/src/main/AndroidManifest.xml"
if ! grep -q 'android:scheme="zencode"' "$MANIFEST"; then
  python3 - "$MANIFEST" <<'PYEOF'
import re
import sys
path = sys.argv[1]
with open(path) as f:
    manifest = f.read()
intent_filter = (
    "\n            <intent-filter>"
    "\n                <action android:name=\"android.intent.action.VIEW\" />"
    "\n                <category android:name=\"android.intent.category.DEFAULT\" />"
    "\n                <category android:name=\"android.intent.category.BROWSABLE\" />"
    "\n                <data"
    "\n                    android:host=\"remote\""
    "\n                    android:scheme=\"zencode\" />"
    "\n            </intent-filter>"
)
# 在 MainActivity 的 <activity …> 开标签结束处插入（属性值内无 “>”，[^>] 安全）
pattern = r'(<activity\b[^>]*android:name="\.MainActivity"[^>]*>)'
manifest, n = re.subn(pattern, lambda m: m.group(1) + intent_filter, manifest, count=1)
if n != 1:
    sys.exit("MainActivity activity tag not found")
with open(path, "w") as f:
    f.write(manifest)
print("zencode deep link intent-filter added")
PYEOF
else
  echo "zencode intent-filter already present"
fi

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
