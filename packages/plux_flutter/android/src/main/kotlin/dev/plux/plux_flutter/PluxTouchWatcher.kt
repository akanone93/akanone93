// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package dev.plux.plux_flutter

import android.os.Build
import android.view.MotionEvent
import android.view.Window

/**
 * Sees the touches of [window] before Flutter does, and remembers whether the
 * last one came through a window of another app (SEC-093, ADR-0145). It passes
 * every touch on unchanged.
 */
internal class PluxTouchWatcher(private val window: Window) {
    /** Whether the last touch came through another window. */
    var obscured = false
        private set

    private val original: Window.Callback? = window.callback
    private val watching: Window.Callback? = original?.let { Watching(it) }

    init {
        if (watching != null) window.callback = watching
    }

    /** Gives the window its callback back, unless somebody replaced it since. */
    fun stop() {
        if (watching != null && window.callback === watching) window.callback = original
    }

    /** Notes the [flags] of a touch. */
    internal fun note(flags: Int) {
        obscured = flags and OBSCURED != 0
    }

    private inner class Watching(private val next: Window.Callback) : Window.Callback by next {
        override fun dispatchTouchEvent(event: MotionEvent?): Boolean {
            event?.let { note(it.flags) }
            return next.dispatchTouchEvent(event)
        }
    }

    internal companion object {
        /** Wholly covered at the touch, or, from API 29 on, in any part. */
        val OBSCURED: Int =
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                MotionEvent.FLAG_WINDOW_IS_OBSCURED or MotionEvent.FLAG_WINDOW_IS_PARTIALLY_OBSCURED
            } else {
                MotionEvent.FLAG_WINDOW_IS_OBSCURED
            }
    }
}
