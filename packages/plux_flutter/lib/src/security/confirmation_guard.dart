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

  @override
  Future<void> start() => _set(enabled: true);

  @override
  Future<void> stop() => _set(enabled: false);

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
