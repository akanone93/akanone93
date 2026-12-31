// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// What the phone says about itself in a pass (SEC-113, ADR-0152).
library;

import 'package:plux_flutter/src/platform/runtime_channel.dart';

/// A statement about the phone at the moment of a call. It helps an
/// application to notice a fraud in progress and proves nothing.
enum PluxPhoneHint {
  /// A phone or internet call rings or runs. iOS answers `unknown`.
  call,

  /// The screen is recorded or shown elsewhere. Android tells an app only of
  /// a second display, so without one the answer there is `unknown`.
  screen,

  /// A foreign app can read the screen and press buttons, or lies over the
  /// app. iOS answers `unknown`.
  remote,
}

/// Reads the [asked] hints: `yes`, `no`, or `unknown` for whatever the
/// platform does not answer in time.
Future<Map<String, String>> readPhoneHints(
  Set<PluxPhoneHint> asked, {
  RuntimeChannel channel = const RuntimeChannel(),
  Duration timeout = const Duration(milliseconds: 500),
}) async {
  Map<Object?, Object?>? said;
  try {
    said = await channel
        .invokeMethod<Map<Object?, Object?>>('phoneHints')
        .timeout(timeout);
  } on Object {
    // Nothing is known; the call itself goes on.
  }
  return {
    for (final h in asked)
      h.name: switch (said?[h.name]) {
        true => 'yes',
        false => 'no',
        _ => 'unknown',
      },
  };
}
