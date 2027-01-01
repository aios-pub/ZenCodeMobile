#!/usr/bin/env python3
"""向 gen 的 app/build.gradle.kts 注入 release 签名配置（读环境变量）。

gen 每次由 `tauri android init` 重新生成，release 构建无 signingConfig——
debug 包用各机器自生成的调试密钥，覆盖安装必然签名冲突。本补丁让
release 构建在提供 ZENCODE_KEYSTORE_FILE / ZENCODE_KEYSTORE_PASSWORD /
ZENCODE_KEY_ALIAS / ZENCODE_KEY_PASSWORD 环境变量时使用固定签名；
未提供（本地调试构建）时保持原样。幂等：已注入则跳过。
"""
import sys

path = sys.argv[1]
with open(path) as f:
    gradle = f.read()

if "ZENCODE_KEYSTORE_FILE" in gradle:
    print("release signing already injected")
    sys.exit(0)

signing = (
    "    signingConfigs {\n"
    '        create("release") {\n'
    '            val storeFilePath = System.getenv("ZENCODE_KEYSTORE_FILE")\n'
    '            if (storeFilePath != null && file(storeFilePath).exists()) {\n'
    "                storeFile = file(storeFilePath)\n"
    '                storePassword = System.getenv("ZENCODE_KEYSTORE_PASSWORD")\n'
    '                keyAlias = System.getenv("ZENCODE_KEY_ALIAS")\n'
    '                keyPassword = System.getenv("ZENCODE_KEY_PASSWORD")\n'
    "            }\n"
    "        }\n"
    "    }\n"
    "    buildTypes {"
)
assert "    buildTypes {" in gradle, "buildTypes block not found"
gradle = gradle.replace("    buildTypes {", signing, 1)

old_release = '        getByName("release") {\n            optimization {'
new_release = (
    '        getByName("release") {\n'
    '            signingConfig = signingConfigs.getByName("release")\n'
    "            optimization {"
)
assert old_release in gradle, "release block not found"
gradle = gradle.replace(old_release, new_release, 1)

with open(path, "w") as f:
    f.write(gradle)
print("release signing injected")
