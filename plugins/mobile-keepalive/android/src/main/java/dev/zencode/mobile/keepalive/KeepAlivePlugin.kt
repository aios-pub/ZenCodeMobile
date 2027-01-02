// ZenCode 保活插件入口：挂接 Tauri 命令 keepalive_start / keepalive_stop。
// 设计与旧原生壳（packages/android RemoteControlKeepAliveService）一致：
// 前台服务只降低进程被冻结/网络被收紧的概率，不改变业务事实源。
// 另承载壳侧会话 UI：远控页上的原生「切换账号」悬浮 chip（点击经 Channel
// 回 Rust 导航回启动页账号区——无损切换，不碰官方页面 DOM，R1）。
package dev.zencode.mobile.keepalive

import android.Manifest
import android.app.Activity
import android.app.AlertDialog
import android.content.Context
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.util.Log
import android.util.TypedValue
import android.view.ContextThemeWrapper
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.TextView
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
import org.json.JSONArray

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

// 账号选择器参数。账号列表是 JSON 数组字符串（Rust 侧 serde camelCase → accountsJson），
// Kotlin 用 org.json 解析，避开 plain Jackson 对泛型字段的反序列化。@InvokeArg 同上。
@InvokeArg
class AccountPickerArgs {
    var accountsJson: String = "[]"
    var current: String? = null
}

private data class PickerItem(
    val id: String,
    val name: String,
    val provider: String,
    val expired: Boolean,
)

// 选择器配色（对齐官方远控页深色主题与 chip 紫色）
private const val PICKER_ACCENT = 0xFFB9A8FF.toInt()
private const val PICKER_TEXT = 0xFF9A9A9E.toInt()

@TauriPlugin(
    permissions = [
        Permission(strings = [Manifest.permission.POST_NOTIFICATIONS], alias = "notifications")
    ]
)
class KeepAlivePlugin(private val activity: Activity) : Plugin(activity) {

    private var permissionInvoke: Invoke? = null
    private var chip: TextView? = null
    private var switcherHandler: Channel? = null
    private var picker: AlertDialog? = null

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
                    // 点击 → 通知 Rust 读保险箱并弹原生账号选择器（不离开远控页）
                    sendSwitcher { put("tapped", true) }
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
            picker?.dismiss()
            picker = null
        }
        invoke.resolve()
    }

    // 原生账号选择器：深色 Material 对话框覆盖在远控页上（不导航）。列出保险箱账号
    // （当前标记 / 过期徽章）+「添加账号」+「取消」；选中经 Channel 回 Rust 走
    // connect_account（应用槽位 → 该账号电脑列表），取消则原地不动。
    @Command
    fun showAccountPicker(invoke: Invoke) {
        val args = try {
            invoke.parseArgs(AccountPickerArgs::class.java)
        } catch (e: Exception) {
            Log.e("chip", "showAccountPicker parseArgs failed: $e")
            invoke.reject("picker-parse: ${e.message}")
            return
        }
        val items = try {
            val arr = JSONArray(args.accountsJson)
            (0 until arr.length()).map { i ->
                val o = arr.getJSONObject(i)
                PickerItem(
                    id = o.optString("id"),
                    name = o.optString("name"),
                    provider = o.optString("provider"),
                    expired = o.optBoolean("expired"),
                )
            }
        } catch (e: Exception) {
            Log.e("chip", "accountsJson parse failed: $e")
            invoke.reject("picker-json: ${e.message}")
            return
        }
        val current = args.current
        activity.runOnUiThread {
            if (activity.isFinishing || activity.isDestroyed) return@runOnUiThread
            picker?.dismiss()
            val density = activity.resources.displayMetrics.density
            val ctx = ContextThemeWrapper(activity, android.R.style.Theme_Material_Dialog)
            val root = LinearLayout(ctx).apply {
                orientation = LinearLayout.VERTICAL
                setPadding((20 * density).toInt(), (16 * density).toInt(), (20 * density).toInt(), (4 * density).toInt())
            }
            root.addView(TextView(ctx).apply {
                text = "选择账号"
                setTextColor(Color.WHITE)
                setTypeface(typeface, Typeface.BOLD)
                setTextSize(TypedValue.COMPLEX_UNIT_SP, 18f)
                setPadding(0, 0, 0, (12 * density).toInt())
            })
            if (items.isEmpty()) {
                root.addView(TextView(ctx).apply {
                    text = "还没有保存的账号，先添加一个。"
                    setTextColor(PICKER_TEXT)
                    setTextSize(TypedValue.COMPLEX_UNIT_SP, 14f)
                    setPadding(0, 0, 0, (12 * density).toInt())
                })
            }
            for (item in items) {
                val subtitle = buildString {
                    append(item.provider)
                    if (item.expired) append(" · 需重新登录")
                }
                root.addView(
                    pickerRow(
                        ctx = ctx,
                        density = density,
                        title = item.name,
                        subtitle = subtitle,
                        badge = if (item.id == current) "当前" else null,
                        titleColor = Color.WHITE,
                    ) {
                        picker?.dismiss()
                        picker = null
                        sendSwitcher { put("id", item.id) }
                    },
                )
            }
            root.addView(
                pickerRow(
                    ctx = ctx,
                    density = density,
                    title = "＋ 添加账号",
                    subtitle = "登录另一个账号，不影响已保存的账号",
                    badge = null,
                    titleColor = PICKER_ACCENT,
                ) {
                    picker?.dismiss()
                    picker = null
                    sendSwitcher { put("add", true) }
                },
            )
            val dialog = AlertDialog.Builder(ctx)
                .setView(root)
                .setNegativeButton("取消") { d, _ -> d.dismiss() }
                .create()
            dialog.setOnDismissListener { picker = null }
            picker = dialog
            dialog.show()
            Log.d("chip", "account picker shown: ${items.size} account(s), current=$current")
        }
        invoke.resolve()
    }

    /** 经 switcherShow 传入的 Channel 向 Rust 回传一条消息（无句柄时忽略）。 */
    private fun sendSwitcher(build: JSObject.() -> Unit) {
        val handler = switcherHandler ?: return
        val payload = JSObject()
        payload.build()
        handler.send(payload)
    }

    /** 选择器行：标题（+ 可选徽章）与副标题，整行可点、带水波纹。 */
    private fun pickerRow(
        ctx: Context,
        density: Float,
        title: String,
        subtitle: String,
        badge: String?,
        titleColor: Int,
        onClick: () -> Unit,
    ): View {
        val row = LinearLayout(ctx).apply {
            orientation = LinearLayout.VERTICAL
            val out = TypedValue()
            ctx.theme.resolveAttribute(android.R.attr.selectableItemBackground, out, true)
            setBackgroundResource(out.resourceId)
            setPadding((12 * density).toInt(), (12 * density).toInt(), (12 * density).toInt(), (12 * density).toInt())
        }
        val header = LinearLayout(ctx).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        header.addView(TextView(ctx).apply {
            text = title
            setTextColor(titleColor)
            setTypeface(typeface, Typeface.BOLD)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 16f)
        })
        if (badge != null) {
            header.addView(TextView(ctx).apply {
                text = badge
                setTextColor(PICKER_ACCENT)
                setTextSize(TypedValue.COMPLEX_UNIT_SP, 11f)
                background = GradientDrawable().apply {
                    cornerRadius = 8 * density
                    setColor(0x33B9A8FF)
                }
                setPadding((8 * density).toInt(), (2 * density).toInt(), (8 * density).toInt(), (2 * density).toInt())
                layoutParams = LinearLayout.LayoutParams(
                    ViewGroup.LayoutParams.WRAP_CONTENT,
                    ViewGroup.LayoutParams.WRAP_CONTENT,
                ).apply { marginStart = (8 * density).toInt() }
            })
        }
        row.addView(header)
        row.addView(TextView(ctx).apply {
            text = subtitle
            setTextColor(PICKER_TEXT)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
            setPadding(0, (2 * density).toInt(), 0, 0)
        })
        row.setOnClickListener { onClick() }
        return row
    }
}
