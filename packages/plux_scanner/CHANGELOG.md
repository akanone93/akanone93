<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# Changelog

## Unreleased

- **A scanner speaks the locale of the page (RT-060, I18N-004, build log #479):** with no texts of its host's own, a scanner's torch, retry, error and read announcements were English ("Turn the torch on" under German); they now come from the runtime strings `plux.scanner.*` (`ScannerTexts.of`).
- **One scanner holds the camera at a time (RT-060, build log #468):** mt-l2's "back" and "front" `QrScanner`s each started a camera session, the second took the first one's camera, and both previews showed the front camera. A scanner now takes the camera's lease (`CameraLease`) before it opens a session; one that cannot shows "The camera is in use by another scanner" (`ScannerTexts.inUse`), fires `onError` once with `inUse` (`ScanErrorCodes.inUse`), and opens its camera once the holder has stopped its session. The error state is drawn smaller in a box shorter than it, as mt-l2's 120 dp scanners are, instead of overflowing.
- `QrScanner`, `BarcodeScanner` and `QrCodeView` (`PluxScannerWidgets`): an inline camera preview with a viewfinder, torch, debounced continuous detection, a live-region announcement and an error state with retry; a QR code painted from the module matrix of `qr`.
- Decision B21: on Android the scanners use ML Kit's unbundled barcode model through Google Play services (about 200 KB instead of about 2.4 MB), requested in the background at the first app open; where Play services is missing or the model is not there, ZXing-C++ 2.3.0 reads frames through FFI, offline (`PluxScannerConfig.engine`); the fallback's default camera is CameraX in the package's Android plugin (`AndroidFrameSource`: preview in a Flutter texture, luminance frames at up to 10 a second), replaceable through `PluxScannerConfig.frameSource`. The host adds `dev.steenbakker.mobile_scanner.useUnbundled=true` to `android/gradle.properties`. iOS keeps Vision.
- `scanCode` now runs on the same scanner view.

## 0.1.0

The first release: `PluxScanner`, the device package behind the `scanCode` action, on `mobile_scanner` (ML Kit on Android).
