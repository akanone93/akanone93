// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package dev.plux.plux_flutter

/** What the plugin tells `plux_native`, once the library is loaded. */
internal object PluxNative {
    /** Gives Dart the runtime's directory, as UTF-8, so that it need not ask the main thread (NFR-001). */
    @JvmStatic
    external fun setStorageDirectory(path: ByteArray)
}
