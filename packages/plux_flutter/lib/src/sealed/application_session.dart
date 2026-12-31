// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// The session of the user with the application behind the gateway (SEC-111,
/// ADR-0152). The token lives on the sync isolate and in the hardware
/// wrapped store; the UI isolate and page code get [ApplicationUser] only.
library;

import 'dart:async';
import 'dart:convert';

import 'package:plux_flutter/src/errors/plux_exception.dart';
import 'package:plux_flutter/src/sealed/application_security.dart';
import 'package:plux_flutter/src/store/kv_store.dart' show SecretStore;
import 'package:plux_flutter/src/verify/jcs.dart';

/// What a page may know of the session.
final class ApplicationUser {
  /// Creates the description.
  const ApplicationUser({
    required this.signedIn,
    this.role,
    this.attributes = const {},
    this.changed = false,
  });

  /// Nobody is signed in.
  static const ApplicationUser none = ApplicationUser(signedIn: false);

  /// Whether a session exists.
  final bool signedIn;

  /// The role that the application named.
  final String? role;

  /// The attributes that the host's configuration names.
  final Map<String, String> attributes;

  /// Whether the person or the role is another than before, so that what
  /// plugins hold is cleared before the next page.
  final bool changed;

  /// This description with [changed].
  ApplicationUser withChanged({required bool changed}) => ApplicationUser(
    signedIn: signedIn,
    role: role,
    attributes: attributes,
    changed: changed,
  );
}

/// Holds the session.
final class ApplicationSession {
  /// Creates the holder over the host's [config].
  ApplicationSession(this.config, this._secrets, this._name, this._clock);

  /// The host's configuration.
  final PluxApplicationSession config;

  final SecretStore? _secrets;
  final String _name;
  final DateTime Function() _clock;

  _Held? _held;
  Future<void>? _restoring;

  /// The token, or null without a session. It is put into a pass and
  /// nowhere else.
  String? get token => _held?.token;

  /// What a page may know.
  ApplicationUser get user => switch (_held) {
    null => ApplicationUser.none,
    final h => ApplicationUser(
      signedIn: true,
      role: h.role,
      attributes: h.attributes,
    ),
  };

  /// Whether a fifth or less of the token's life is left.
  bool get due {
    final h = _held;
    if (h == null) return false;
    final left = h.expiresMs - _clock().millisecondsSinceEpoch;
    return left * 5 <= h.expiresMs - h.takenMs;
  }

  /// Reads the session of the last run, once.
  Future<void> restore() => _restoring ??= _restore();

  Future<void> _restore() async {
    try {
      final text = await _secrets?.read(_name);
      if (text != null) _held ??= _Held.decode(text);
    } on Object {
      // Unreadable storage means no session: the user signs in again.
    }
  }

  /// Takes the session out of the [answer] of a named operation and returns
  /// what is left of the answer for the page.
  ///
  /// [start] says that the operation starts a session; a renewal without a
  /// role or attributes keeps those of the session.
  ///
  /// Throws [PluxException] when the answer names no valid token.
  Future<({Object? rest, ApplicationUser user})> take(
    Object? answer, {
    required bool start,
  }) async {
    final token = _at(answer, config.token);
    final expires = _at(answer, config.expiresAt);
    final end = expires is String ? DateTime.tryParse(expires) : null;
    if (token is! String || token.isEmpty || end == null) {
      // The answer asks for a further step, such as a second factor.
      if (start && token == null) return (rest: answer, user: user);
      throw const PluxException(
        PluxErrorCode.dataMappingFailed,
        'the answer of a session operation has no valid token',
      );
    }
    final before = _held;
    String? text(String? pointer) => switch (_at(answer, pointer)) {
      final String s when s.isNotEmpty => s,
      final num n => '$n',
      final bool b => '$b',
      _ => null,
    };
    final held = _Held(
      token: token,
      takenMs: _clock().millisecondsSinceEpoch,
      expiresMs: end.millisecondsSinceEpoch,
      person: text(config.person) ?? (start ? null : before?.person),
      role: text(config.role) ?? (start ? null : before?.role),
      attributes: {
        if (!start) ...?before?.attributes,
        for (final e in config.attributes.entries) e.key: ?text(e.value),
      },
    );
    _held = held;
    await _write(held);
    final changed =
        start &&
            (before == null || before.person == null || held.person == null) ||
        before?.person != held.person ||
        before?.role != held.role;
    return (
      rest: _without(answer, config.token),
      user: user.withChanged(changed: changed),
    );
  }

  /// Forgets the session.
  Future<ApplicationUser> end() async {
    final had = _held != null;
    _held = null;
    try {
      await _secrets?.delete(_name);
    } on Object {
      // The token is gone from memory; the stored one has an end of its own.
    }
    return ApplicationUser.none.withChanged(changed: had);
  }

  Future<void> _write(_Held held) async {
    try {
      await _secrets?.write(_name, held.encode());
    } on Object {
      // The session lasts for this run.
    }
  }
}

final class _Held {
  const _Held({
    required this.token,
    required this.takenMs,
    required this.expiresMs,
    required this.person,
    required this.role,
    required this.attributes,
  });

  factory _Held.decode(String text) {
    final m = jsonDecode(text) as Map<String, Object?>;
    return _Held(
      token: m['token']! as String,
      takenMs: m['taken']! as int,
      expiresMs: m['expires']! as int,
      person: m['person'] as String?,
      role: m['role'] as String?,
      attributes: (m['attributes']! as Map).cast(),
    );
  }

  final String token;
  final int takenMs;
  final int expiresMs;
  final String? person;
  final String? role;
  final Map<String, String> attributes;

  String encode() => canonicalJson({
    'token': token,
    'taken': takenMs,
    'expires': expiresMs,
    'person': ?person,
    'role': ?role,
    'attributes': attributes,
  });

  @override
  String toString() => 'session([redacted])';
}

List<String> _parts(String pointer) => [
  for (final p in pointer.split('/').skip(1))
    p.replaceAll('~1', '/').replaceAll('~0', '~'),
];

Object? _at(Object? v, String? pointer) {
  if (pointer == null) return null;
  var at = v;
  for (final p in _parts(pointer)) {
    if (at is! Map<String, Object?>) return null;
    at = at[p];
  }
  return at;
}

/// [v] without the member at [pointer].
Object? _without(Object? v, String pointer) {
  Object? cut(Object? at, List<String> path) => at is! Map<String, Object?>
      ? at
      : {
          for (final e in at.entries)
            if (e.key != path.first)
              e.key: e.value
            else if (path.length > 1)
              e.key: cut(e.value, path.sublist(1)),
        };
  return cut(v, _parts(pointer));
}
