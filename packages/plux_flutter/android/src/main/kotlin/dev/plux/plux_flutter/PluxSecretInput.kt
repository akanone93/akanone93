// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package dev.plux.plux_flutter

import android.app.Activity
import android.content.Context
import android.graphics.Typeface
import android.os.Build
import android.util.Base64
import android.util.TypedValue
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.view.WindowManager
import android.view.accessibility.AccessibilityEvent
import android.view.accessibility.AccessibilityNodeInfo
import android.widget.LinearLayout
import android.widget.TextView
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel
import io.flutter.plugin.common.StandardMessageCodec
import io.flutter.plugin.platform.PlatformView
import io.flutter.plugin.platform.PlatformViewFactory
import java.security.KeyStore
import java.security.SecureRandom
import java.security.interfaces.ECPublicKey

/**
 * The keypad of a secret (SEC-112, ADR-0152). The digits live in one array of this view, are
 * sealed here and overwritten; Dart gets how many there are and, at the end, the envelope. No
 * system keyboard, autofill or clipboard takes part: the view has no text field.
 */
internal class PluxSecretInputFactory(
    private val messenger: BinaryMessenger,
    private val activity: () -> Activity?,
) : PlatformViewFactory(StandardMessageCodec.INSTANCE) {
    override fun create(context: Context, viewId: Int, args: Any?): PlatformView =
        PluxSecretInput(context, messenger, viewId, args as? Map<*, *> ?: emptyMap<Any, Any>(), activity)
}

/** How many secret inputs are shown: while there is one, the window is protected. */
internal object PluxSecretGuard {
    private var shown = 0

    /** Whether the page itself asks for the protection, which outlives an input. */
    var pageSecure = false

    /** Whether a confirmation is shown, which stays out of recordings. */
    var confirming = false

    val active get() = shown > 0

    fun enter(activity: Activity?) {
        shown++
        apply(activity)
    }

    fun leave(activity: Activity?) {
        if (shown > 0) shown--
        apply(activity)
    }

    fun apply(activity: Activity?) {
        val window = activity?.window ?: return
        val on = active || pageSecure
        if (on || confirming) window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        else window.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
        window.decorView.filterTouchesWhenObscured = on
        // Other apps cannot draw over the window at all (HIDE_OVERLAY_WINDOWS).
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            try {
                window.setHideOverlayWindows(active)
            } catch (_: SecurityException) {
                // The host app removed the permission; touches through an overlay are dropped.
            }
        }
    }
}

private class PluxSecretInput(
    private val context: Context,
    messenger: BinaryMessenger,
    id: Int,
    args: Map<*, *>,
    private val activity: () -> Activity?,
) : PlatformView, MethodChannel.MethodCallHandler {
    private val channel = MethodChannel(messenger, "dev.plux/secret_input/$id")
    private val least = (args["min"] as? Int ?: 4).coerceIn(1, MOST)
    private val most = (args["max"] as? Int ?: 6).coerceIn(least, MOST)
    private val digits = ByteArray(MOST)
    private var count = 0
    private var enabled = true
    private var guarded = true
    private val root = LinearLayout(context)

    init {
        channel.setMethodCallHandler(this)
        val window = activity()
        PluxSecretGuard.enter(window)
        build(args)
    }

    override fun getView(): View = root

    override fun dispose() {
        wipe()
        channel.setMethodCallHandler(null)
        if (guarded) PluxSecretGuard.leave(activity())
        guarded = false
    }

    override fun onMethodCall(call: MethodCall, result: MethodChannel.Result) {
        when (call.method) {
            "clear" -> {
                wipe()
                changed()
                result.success(null)
            }
            "enable" -> {
                enabled = call.arguments == true
                root.alpha = if (enabled) 1f else 0.4f
                result.success(null)
            }
            "seal" -> seal(call, result)
            else -> result.notImplemented()
        }
    }

    /** Seals what was typed and forgets it, whether or not it worked. */
    private fun seal(call: MethodCall, result: MethodChannel.Result) {
        val typed = digits.copyOf(count)
        wipe()
        changed()
        try {
            if (typed.size < least) return result.error("PLUX_SECRET", "short", null)
            fun <T> arg(name: String): T = call.argument<T>(name) ?: throw IllegalArgumentException(name)
            val sealed = PluxSecretSeal.seal(
                receiver = arg("receiver"),
                info = arg("info"),
                bound = arg("bound"),
                digits = typed,
                content = PluxSecretSeal.Content(
                    purpose = arg("purpose"),
                    hash = arg("hash"),
                    party = arg("party"),
                    device = thumbprint(arg("alias")),
                    nonce = arg("nonce"),
                    time = arg("time"),
                ),
            )
            result.success(mapOf("enc" to sealed.enc, "ct" to sealed.ct))
        } catch (e: Exception) {
            // The class only: a message could name what was sealed.
            result.error("PLUX_SECRET", e.javaClass.simpleName, null)
        } finally {
            typed.fill(0)
        }
    }

    /** The RFC 7638 thumbprint of the key under [alias], read from the keystore and not from Dart. */
    private fun thumbprint(alias: String): String {
        val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        val key = store.getCertificate(alias)?.publicKey as? ECPublicKey ?: throw IllegalArgumentException("alias")
        return PluxSecretSeal.thumbprint(key) { Base64.encodeToString(it, Base64.URL_SAFE or Base64.NO_PADDING or Base64.NO_WRAP) }
    }

    private fun wipe() {
        digits.fill(0)
        count = 0
    }

    private fun changed() = channel.invokeMethod("count", count)

    private fun press(digit: Int) {
        if (!enabled || count >= most) return
        digits[count++] = ('0'.code + digit).toByte()
        changed()
        if (count == most) channel.invokeMethod("done", null)
    }

    private fun done() {
        if (enabled && count >= least) channel.invokeMethod("done", null)
    }

    private fun back() {
        if (!enabled || count == 0) return
        digits[--count] = 0
        changed()
    }

    private fun build(args: Map<*, *>) {
        val order = (0..9).toMutableList()
        if (args["mixed"] == true) order.shuffle(SecureRandom())
        else order.add(order.removeAt(0))
        val style = Style(
            text = (args["textColor"] as? Number)?.toInt() ?: 0xFF000000.toInt(),
            size = (args["textSize"] as? Number)?.toFloat() ?: 24f,
        )
        root.orientation = LinearLayout.VERTICAL
        root.layoutDirection = View.LAYOUT_DIRECTION_LTR
        root.noAutofill()
        val back = args["backLabel"] as? String ?: ""
        val done = args["confirmLabel"] as? String ?: ""
        for (row in 0 until 4) {
            val line = LinearLayout(context)
            line.orientation = LinearLayout.HORIZONTAL
            for (column in 0 until 3) {
                val at = row * 3 + column
                val view = when {
                    at < 9 -> digit(order[at], style)
                    at == 9 && least < most -> key("\u2713", done, style) { done() }
                    at == 10 -> digit(order[9], style)
                    at == 11 -> key("\u232B", back, style) { back() }
                    else -> View(context)
                }
                line.addView(view, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.MATCH_PARENT, 1f))
            }
            root.addView(line, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, 1f))
        }
    }

    private fun View.noAutofill() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            importantForAutofill = View.IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS
        }
    }

    private fun digit(value: Int, style: Style) = key(value.toString(), value.toString(), style) { press(value) }

    private fun key(label: String, spoken: String, style: Style, tap: () -> Unit): View {
        val v = Key(context)
        v.text = label
        v.contentDescription = spoken
        v.gravity = Gravity.CENTER
        v.typeface = Typeface.DEFAULT
        v.setTextColor(style.text)
        v.setTextSize(TypedValue.COMPLEX_UNIT_SP, style.size)
        // A key shows no ripple: its trace would be a picture of the secret.
        v.background = null
        v.isClickable = true
        v.isFocusable = true
        v.filterTouchesWhenObscured = true
        v.setOnClickListener { tap() }
        return v
    }

    private class Style(val text: Int, val size: Float)

    /** A key that ignores a touch which passed through another app's window. */
    private class Key(context: Context) : TextView(context) {
        override fun onFilterTouchEventForSecurity(event: MotionEvent): Boolean {
            val partly = Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q &&
                event.flags and MotionEvent.FLAG_WINDOW_IS_PARTIALLY_OBSCURED != 0
            return !partly && super.onFilterTouchEventForSecurity(event)
        }

        override fun onInitializeAccessibilityNodeInfo(info: AccessibilityNodeInfo) {
            super.onInitializeAccessibilityNodeInfo(info)
            info.className = "android.widget.Button"
            // Accessibility services other than a screen reader see no key (API 34).
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
                info.isAccessibilityDataSensitive = true
            }
        }

        // Which key was touched is never announced to other apps as an event.
        override fun sendAccessibilityEventUnchecked(event: AccessibilityEvent) {
            if (event.eventType != AccessibilityEvent.TYPE_VIEW_CLICKED) super.sendAccessibilityEventUnchecked(event)
        }
    }

    private companion object {
        /** The most digits a secret may have. */
        const val MOST = 12
    }
}
