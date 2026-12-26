// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'package:e2e_native/src/screens.dart';
import 'package:flutter/material.dart';
import 'package:plux_flutter/plux_flutter.dart';

/// The host's side of Plux: the auth delegate, the native screen, slot and
/// action plugin pages use, and the app's navigator.
final class NativeHost implements PluxAuthDelegate {
  /// The app's navigator, shared by native screens and Plux pages.
  final navigatorKey = GlobalKey<NavigatorState>();

  /// The prompts plugin pages asked the `scan` action with.
  final List<String> scans = [];

  String? _token;

  @override
  bool get isAuthenticated => _token != null;

  @override
  Future<String?> accessToken() async => _token;

  @override
  Future<String?> refresh() async => null;

  @override
  void onLogout() => _token = null;

  /// Signs the user in and tells Plux (NAV-013).
  void signIn() {
    _token = 'session';
    Plux.notifyAuthChanged();
  }

  /// Signs the user out and tells Plux (NAV-013).
  void signOut() {
    _token = null;
    Plux.notifyAuthChanged();
  }

  /// The native screen `profile`, which returns whether the user confirmed
  /// it (NAV-002).
  Map<String, PluxNativeRoute<Object?, Object?>> get nativeRoutes => {
    'profile': PluxNativeRoute<String, bool>(
      params: (json) => json['userId']! as String,
      builder: (context, userId) => ProfileScreen(userId: userId),
    ),
  };

  /// The native widget `Counter` inside plugin pages (WGT-033).
  Map<String, PluxNativeSlot> get nativeSlots => {
    'Counter': PluxNativeSlot(
      (context, slot) => NativeCounter(
        label: slot['label']! as String,
        onTap: (count) => slot.emit('onTap', count),
      ),
    ),
  };

  /// The native action `scan` plugin pages call (ACT-060).
  Map<String, PluxNativeAction<Object?, Object?>> get nativeActions => {
    'scan': PluxNativeAction<String, String>(
      input: (json) => json['prompt']! as String,
      handler: (prompt) {
        scans.add(prompt);
        return 'code-${scans.length}';
      },
    ),
  };
}
