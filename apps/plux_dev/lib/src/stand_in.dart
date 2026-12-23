// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'package:flutter/foundation.dart';
import 'package:plux_devtools/plux_devtools.dart';
import 'package:plux_flutter/plux_flutter.dart';

/// The stand-in signed-in user of a dev session (DEV-005, ADR-0121, build
/// log row 417).
///
/// The Dev app has no auth delegate and cannot run an app's native sign-in,
/// so a page behind a sign-in guard (NAV-009) never opened there. While the
/// developer stands a user in, the Dev app, as the host, sets an auth
/// delegate that says a user is signed in and never has a token: a guard on
/// `user.authenticated` allows the page, and a source that needs the user's
/// token still fails with PLX-5107 (HST-010).
///
/// It exists only in a debug build, only while the dev session it was
/// started in is paired, and ends with that session, with the app's logout,
/// and when the app is left.
final class DevStandIn {
  /// Stands a user in for [session], setting the delegate with
  /// [setAuthDelegate] (`Plux.setAuthDelegate` in the Dev app).
  /// [debugBuild] is false in a release or profile build, which refuses it.
  DevStandIn({
    required this._session,
    required void Function(PluxAuthDelegate? delegate) setAuthDelegate,
    this._debugBuild = kDebugMode,
  }) : _set = setAuthDelegate {
    _session.state.addListener(_follow);
  }

  final PluxDevSession _session;
  final void Function(PluxAuthDelegate? delegate) _set;
  final bool _debugBuild;
  final ValueNotifier<bool> _active = ValueNotifier(false);

  /// The session the stand-in was started in; it ends when that one does.
  String? _sessionId;

  /// Whether a user stands in now.
  ValueListenable<bool> get active => _active;

  /// Whether a user may stand in: a debug build with a paired dev session.
  bool get canStart => _debugBuild && _session.state.value is PluxDevPaired;

  /// Stands a user in; false when it is refused (a release or profile
  /// build, no paired session, or no runtime to set it on).
  bool start() {
    if (_active.value) return true;
    final state = _session.state.value;
    if (!_debugBuild || state is! PluxDevPaired) return false;
    try {
      _set(_StandInUser(stop));
    } on Object {
      return false;
    }
    _sessionId = state.sessionId;
    _active.value = true;
    return true;
  }

  /// Ends the stand-in: the app has no signed-in user again.
  void stop() {
    if (!_active.value) return;
    _active.value = false;
    _sessionId = null;
    try {
      _set(null);
    } on Object {
      // The runtime has stopped: there is no delegate left to clear.
    }
  }

  void _follow() {
    final state = _session.state.value;
    if (_active.value &&
        (state is! PluxDevPaired || state.sessionId != _sessionId)) {
      stop();
    }
  }

  /// Ends the stand-in and stops following the session: the app is left.
  void dispose() {
    _session.state.removeListener(_follow);
    stop();
    _active.dispose();
  }
}

/// Signed in, with no token ever.
final class _StandInUser implements PluxAuthDelegate {
  _StandInUser(this._logout);

  final void Function() _logout;

  @override
  bool get isAuthenticated => true;

  @override
  Future<String?> accessToken() async => null;

  @override
  Future<String?> refresh() async => null;

  @override
  void onLogout() => _logout();
}
