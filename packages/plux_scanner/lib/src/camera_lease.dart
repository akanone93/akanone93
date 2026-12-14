// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// Which scanner holds the device's camera (build log row 468).
library;

import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

/// The lease of the camera. `mobile_scanner` and the plugin's CameraX
/// source each drive one camera session per process, shown in one texture:
/// a scanner that started its own session while another ran took that
/// one's camera, and both previews showed the second camera's frames. A
/// scanner takes the lease before it opens a session; one that cannot
/// shows the camera as in use, and is told when the holder lets it go.
final class CameraLease extends ChangeNotifier {
  Object? _holder;

  /// The lease of the camera of [binding]'s process: the camera sessions
  /// it guards belong to the platform, not to a widget tree.
  static CameraLease of(ServicesBinding binding) =>
      _leases[binding] ??= CameraLease();

  /// Takes the lease for [holder]; false while another holder has it.
  bool take(Object holder) {
    if (_holder != null && !identical(_holder, holder)) return false;
    _holder = holder;
    return true;
  }

  /// Lets the lease go when [holder] has it, and tells the scanners waiting
  /// for it once [closed] — the holder's session stopping — completes, so
  /// that none starts the camera while it is still being stopped.
  void release(Object holder, [Future<void>? closed]) {
    if (!identical(_holder, holder)) return;
    _holder = null;
    if (closed == null) return notifyListeners();
    unawaited(
      closed.then<void>((_) {}, onError: (Object _) {}).whenComplete(() {
        if (_holder == null) notifyListeners();
      }),
    );
  }
}

/// The lease of each binding's camera.
final Expando<CameraLease> _leases = Expando('plux scanner camera');
