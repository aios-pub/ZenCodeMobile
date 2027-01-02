// ZenCode 保活插件入口：挂接 Tauri 命令 keepalive_start / keepalive_stop。
// 设计与旧原生壳（packages/android RemoteControlKeepAliveService）一致：
// 前台服务只降低进程被冻结/网络被收紧的概率，不改变业务事实源。
// 另承载壳侧会话 UI：远控页上的原生「切换账号」悬浮 chip（点击经 Channel
// 回 Rust 导航回启动页账号区——无损切换，不碰官方页面 DOM，R1）。
package dev.zencode.mobile.keepalive

import android.Manifest
import android.app.Activity
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.util.TypedValue
import android.view.Gravity
import android.view.ViewGroup
import android.view.WindowManager
import android.widget.FrameLayout
import android.widget.TextView
import android.util.Log
import android.widget.Toast
import app.tauri.PermissionState
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.Permission
import app.tauri.annotation.PermissionCallback
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Channel
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin

// plain Jackson（无 kotlin 模块）无法构造 data class：改无参构造 + var 字段，
// 依赖 mapper 的 FIELD/ANY 可见性与 Channel 反序列化器。
// 必须加 @InvokeArg：Tauri 运行时的 consumer-rules 只 keep @TauriPlugin 类、
// @Command 方法和 @InvokeArg 类；缺注解时 release 变体的 R8 会把无直接引用的
// 无参构造与字段全部裁掉（mapping 里只剩空壳类），parseArgs 报 "no Creators"。
// debug 变体不跑 R8，所以只在 release 复现——v0.7.10–v0.7.14 真机 chip 缺失的根因
// （2027-01-02，本地 release 变体模拟器复现并经 mapping 坐实）。
@InvokeArg
class SwitcherShowArgs {
    var handler: Channel? = null
}

// 错误透出 Toast（chip-err / ka-stop-err）；plain Jackson 安全 + R8 keep，同上。
@InvokeArg
class DebugToastArgs {
    var msg: String = ""
}

@TauriPlugin(
    permissions = [
        Permission(strings = [Manifest.permission.POST_NOTIFICATIONS], alias = "notifications")
    ]
)
class KeepAlivePlugin(private val activity: Activity) : Plugin(activity) {

    private var permissionInvoke: Invoke? = null
    private var chip: TextView? = null
    private var switcherHandler: Channel? = null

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

    // 远控页悬浮「切换账号」chip：点击把 handler（Rust 侧 Channel）发回 Rust，
    // 由 Rust 导航回启动页账号区（无损切换）。chip 挂在 decorView 上，不进页面 DOM。
    @Command
    fun debugToast(invoke: Invoke) {
        val args = invoke.parseArgs(DebugToastArgs::class.java)
        activity.runOnUiThread {
            Toast.makeText(activity, args.msg, Toast.LENGTH_LONG).show()
        }
        invoke.resolve()
    }

    @Command
    fun switcherShow(invoke: Invoke) {
        val args = try {
            invoke.parseArgs(SwitcherShowArgs::class.java)
        } catch (e: Exception) {
            Log.e("chip", "switcherShow parseArgs failed: $e")
            invoke.reject("chip-parse: ${e.message}")
            return
        }
        switcherHandler = args.handler ?: throw IllegalStateException("handler missing")
        activity.runOnUiThread {
            if (chip != null) {
                return@runOnUiThread
            }
            val density = activity.resources.displayMetrics.density
            val chipView = TextView(activity).apply {
                text = "⇄ 切换账号"
                setTextColor(Color.WHITE)
                setTypeface(typeface, Typeface.BOLD)
                setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
                // 诊断版：高可见紫色实底（定位“看不到按钮”问题）
                background = GradientDrawable().apply {
                    shape = GradientDrawable.RECTANGLE
                    cornerRadius = 18 * density
                    setColor(0xFF5A42C2.toInt())
                }
                setPadding(
                    (12 * density).toInt(),
                    (7 * density).toInt(),
                    (12 * density).toInt(),
                    (7 * density).toInt(),
                )
                elevation = 6 * density
                setOnClickListener {
                    val handler = switcherHandler
                    if (handler != null) {
                        val payload = JSObject()
                        payload.put("tapped", true)
                        handler.send(payload)
                    }
                }
            }
            val params = FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.WRAP_CONTENT,
                FrameLayout.LayoutParams.WRAP_CONTENT,
            ).apply {
                gravity = Gravity.BOTTOM or Gravity.END
                marginEnd = (14 * density).toInt()
                bottomMargin = (28 * density).toInt()
            }
            val decor = activity.window.decorView as? ViewGroup
            Log.d("chip", "decorView as ViewGroup = ${decor != null}, class=${activity.window.decorView.javaClass.name}")
            decor?.addView(chipView, params)
            chip = chipView
            Log.d("chip", "chip added to decorView, parent=${chipView.parent?.javaClass?.name}")
        }
        invoke.resolve()
    }

    @Command
    fun switcherHide(invoke: Invoke) {
        activity.runOnUiThread {
            chip?.let { (it.parent as? ViewGroup)?.removeView(it) }
            chip = null
        }
        invoke.resolve()
    }
}
