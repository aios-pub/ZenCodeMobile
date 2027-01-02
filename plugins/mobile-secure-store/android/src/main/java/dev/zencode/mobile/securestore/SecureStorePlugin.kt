// ZenCode 保险箱静态加密层：AndroidKeyStore AES-256-GCM（密钥不可导出、不可备份）。
// 文件格式：[ivLen: u16 BE][iv][ciphertext]，落盘于 app 私有 filesDir/secure/。
// 调用方是 Rust 保险箱（run_mobile_plugin 直调，不经 JS/ACL——R8：凭据不经过前端）。
package dev.zencode.mobile.securestore

import android.app.Activity
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

// 参数类规则（两条缺一不可）：
// 1. 无参构造 + var 字段——Tauri 的 parseArgs 走纯 Jackson（无 kotlin 模块），
//    data class(val …) 没有无参构造，报 "no Creators"；
// 2. @InvokeArg——Tauri 运行时的 consumer-rules 只 keep @InvokeArg 类；缺注解时
//    release 变体的 R8 会把无直接引用的构造与字段全部裁掉，同样报 "no Creators"。
// 此前两条都违反：secureRead/secureWrite 在 debug 与 release 下都 reject，Rust 侧
// persist() 按"宁明文不丢凭据"静默回落明文——v0.7.8–v0.7.14 的 Keystore 加密实际
// 从未生效（2027-01-02 坐实）。
@InvokeArg
class SecureReadArgs {
    var name: String = ""
}

@InvokeArg
class SecureWriteArgs {
    var name: String = ""
    var content: String = ""
}

@TauriPlugin
class SecureStorePlugin(private val activity: Activity) : Plugin(activity) {

    private fun key(): SecretKey {
        val ks = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (ks.getEntry(ALIAS, null) as? KeyStore.SecretKeyEntry)?.let { return it.secretKey }
        val gen = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
        gen.init(
            KeyGenParameterSpec.Builder(
                ALIAS,
                KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT,
            )
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build(),
        )
        return gen.generateKey()
    }

    private fun fileFor(name: String): File {
        // 名字白名单：防路径穿越（调用方传固定名，此处防御性校验）
        if (!Regex("[A-Za-z0-9._-]+").matches(name)) {
            throw IllegalArgumentException("illegal secure file name")
        }
        val dir = File(activity.filesDir, "secure").apply { mkdirs() }
        return File(dir, name)
    }

    @Command
    fun secureRead(invoke: Invoke) {
        try {
            val args = invoke.parseArgs(SecureReadArgs::class.java)
            val f = fileFor(args.name)
            val payload = JSObject()
            if (f.exists()) {
                val bytes = f.readBytes()
                require(bytes.size >= 2) { "ciphertext too short" }
                val ivLen = ((bytes[0].toInt() and 0xFF) shl 8) or (bytes[1].toInt() and 0xFF)
                require(bytes.size >= 2 + ivLen) { "ciphertext iv truncated" }
                val iv = bytes.copyOfRange(2, 2 + ivLen)
                val ct = bytes.copyOfRange(2 + ivLen, bytes.size)
                val cipher = Cipher.getInstance("AES/GCM/NoPadding")
                cipher.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, iv))
                payload.put("content", String(cipher.doFinal(ct), Charsets.UTF_8))
            }
            // 文件不存在 → 空 payload（content 缺省 = null），Rust 走明文 legacy 迁移路径
            invoke.resolve(payload)
        } catch (e: Exception) {
            invoke.reject("secure-read-failed: ${e.javaClass.simpleName}: ${e.message ?: ""}")
        }
    }

    @Command
    fun secureWrite(invoke: Invoke) {
        try {
            val args = invoke.parseArgs(SecureWriteArgs::class.java)
            val f = fileFor(args.name)
            val cipher = Cipher.getInstance("AES/GCM/NoPadding")
            cipher.init(Cipher.ENCRYPT_MODE, key())
            val ct = cipher.doFinal(args.content.toByteArray(Charsets.UTF_8))
            val iv = cipher.iv
            val out = ByteArray(2 + iv.size + ct.size)
            out[0] = ((iv.size shr 8) and 0xFF).toByte()
            out[1] = (iv.size and 0xFF).toByte()
            iv.copyInto(out, 2)
            ct.copyInto(out, 2 + iv.size)
            f.writeBytes(out)
            invoke.resolve()
        } catch (e: Exception) {
            invoke.reject("secure-write-failed: ${e.javaClass.simpleName}: ${e.message ?: ""}")
        }
    }

    companion object {
        private const val ALIAS = "zencode_secure_vault"
    }
}
