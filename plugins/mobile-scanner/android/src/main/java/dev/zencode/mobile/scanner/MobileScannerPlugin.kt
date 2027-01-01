// ZenCode 扫码插件：zxing-android-embedded（无 GMS 依赖）。
// 相机运行时权限走 Tauri 插件基类的权限桥（requestPermissionForAlias），
// 先显式申请（系统弹窗），授权后扫码命令才会启动取景。
package dev.zencode.mobile.scanner

import android.Manifest
import android.app.Activity
import android.content.Intent
import app.tauri.PermissionState
import app.tauri.annotation.Command
import app.tauri.annotation.Permission
import app.tauri.annotation.PermissionCallback
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import com.journeyapps.barcodescanner.ScanContract
import com.journeyapps.barcodescanner.ScanOptions

@TauriPlugin(
    permissions = [
        Permission(strings = [Manifest.permission.CAMERA], alias = "camera")
    ]
)
class MobileScannerPlugin(private val activity: Activity) : Plugin(activity) {

    private var pendingInvoke: Invoke? = null
    private var permissionInvoke: Invoke? = null

    @Command
    fun requestCameraPermission(invoke: Invoke) {
        permissionInvoke = invoke
        requestPermissionForAlias("camera", invoke, "cameraPermissionCallback")
    }

    @PermissionCallback
    fun cameraPermissionCallback(invoke: Invoke) {
        val granted = getPermissionState("camera") == PermissionState.GRANTED
        val payload = JSObject()
        payload.put("granted", granted)
        permissionInvoke?.resolve(payload)
        permissionInvoke = null
    }

    @Command
    fun scan(invoke: Invoke) {
        if (getPermissionState("camera") != PermissionState.GRANTED) {
            invoke.reject("camera-permission-required")
            return
        }
        resultSink = { content ->
            if (content.isNullOrEmpty()) {
                invoke.reject("cancelled")
            } else {
                val payload = JSObject()
                payload.put("content", content)
                invoke.resolve(payload)
            }
        }
        activity.startActivity(Intent(activity, ScannerBridgeActivity::class.java))
    }

    companion object {
        @Volatile
        var resultSink: ((String?) -> Unit)? = null

        // 由 ScannerBridgeActivity 在收到扫码结果时调用（同进程）
        fun emitResult(content: String?) {
            resultSink?.invoke(content)
            resultSink = null
        }
    }
}
