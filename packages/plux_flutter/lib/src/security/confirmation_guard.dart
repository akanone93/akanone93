// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// Whether somebody else may see or cover a confirmation (SEC-093, ADR-0145).
library;

import 'package:flutter/services.dart';

/// What the platform knows about the screen a confirmation is on.
abstract interface class ConfirmationGuard {
  /// Begins to watch, for one confirmation. Where the platform can keep the
  /// screen out of recordings, it does so until [stop].
  Future<void> start();

  /// Whether the last touch came through another app's window, or the screen
  /// is being recorded or shared now.
  Future<bool> watched();

  /// Ends what [start] began.
  Future<void> stop();
}

/// The guard of the platform. Where it does not answer, the screen counts as
/// watched: a confirmation never looks safer than it is known to be.
final class PlatformConfirmationGuard implements ConfirmationGuard {
  /// Creates the guard.
  const PlatformConfirmationGuard();

  static const _channel = MethodChannel('dev.plux/runtime');

  /// The confirmations on screen, of the host and its mini apps: the one
  /// that ends first leaves the other its guard (HST-020).
  static int _running = 0;

  @override
  Future<void> start() {
    _running++;
    return _set(enabled: true);
  }

  @override
  Future<void> stop() async {
    if (_running > 0 && --_running > 0) return;
    await _set(enabled: false);
  }

  Future<void> _set({required bool enabled}) async {
    try {
      await _channel.invokeMethod<void>('confirmationGuard', {
        'enabled': enabled,
      });
    } on PlatformException {
      // [watched] says so.
    } on MissingPluginException {
      // [watched] says so.
    }
  }

  @override
  Future<bool> watched() async {
    try {
      return await _channel.invokeMethod<bool>('confirmationWatched') ?? true;
    } on PlatformException {
      return true;
    } on MissingPluginException {
      return true;
    }
  }
}
