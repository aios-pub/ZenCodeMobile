// ZenCode 保活插件入口：挂接 Tauri 命令 keepalive_start / keepalive_stop。
// 设计与旧原生壳（packages/android RemoteControlKeepAliveService）一致：
// 前台服务只降低进程被冻结/网络被收紧的概率，不改变业务事实源。
package dev.zencode.mobile.keepalive

import android.Manifest
import android.app.Activity
import android.view.WindowManager
import app.tauri.annotation.Command
import app.tauri.annotation.Permission
import app.tauri.annotation.PermissionCallback
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.Plugin

@TauriPlugin(
    permissions = [
        Permission(strings = [Manifest.permission.POST_NOTIFICATIONS], alias = "notifications")
    ]
)
class KeepAlivePlugin(private val activity: Activity) : Plugin(activity) {

    private var permissionInvoke: Invoke? = null

    @Command
    fun requestNotificationPermission(invoke: Invoke) {
        permissionInvoke = invoke
        requestPermissionForAlias("notifications", invoke, "notificationPermissionCallback")
    }

    @PermissionCallback
    fun notificationPermissionCallback(invoke: Invoke) {
        permissionInvoke?.resolve()
        permissionInvoke = null
    }

    @Command
    fun keepaliveStart(invoke: Invoke) {
        activity.window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        KeepAliveService.start(activity)
        invoke.resolve()
    }

    @Command
    fun keepaliveStop(invoke: Invoke) {
        activity.window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        KeepAliveService.stop(activity)
        invoke.resolve()
    }
}
