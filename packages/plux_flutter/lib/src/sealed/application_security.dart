// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// What the host app is built with to reach the application behind the
/// gateway directly (SEC-033, SEC-034, ADR-0150).
library;

import 'dart:convert';
import 'dart:typed_data';

import 'package:plux_flutter/src/errors/plux_exception.dart';
import 'package:plux_flutter/src/security/p256.dart';

/// The way of a data source's calls, from the weakest to the strongest.
enum PluxTransport {
  /// The gateway maps the request; the default.
  mapped,

  /// The gateway passes the call on unchanged and can read it.
  direct,

  /// The runtime seals the call; only the application can read it.
  sealed;

  /// The transport named [name], or null.
  static PluxTransport? named(Object? name) =>
      name == null ? mapped : values.asNameMap()[name];
}

/// The application behind the gateway: its name, its two root keys and the
/// weakest way on which the app calls it. All of it is part of the host app;
/// no server can change it.
final class PluxApplicationSecurity {
  /// Creates the configuration.
  const PluxApplicationSecurity({
    required this.application,
    required this.label,
    required this.environment,
    required this.roots,
    required this.keysPath,
    this.minimumTransport = PluxTransport.mapped,
    this.secondAddress,
  });

  /// The name of the application in its key document and in every call.
  final String application;

  /// The label that separates this application's messages from those of
  /// another protocol, such as `example`.
  final String label;

  /// The environment in the key document. It is the application's name for
  /// it, not Plux's.
  final String environment;

  /// The two root keys by key ID: uncompressed points of P-256 in base64.
  final Map<String, String> roots;

  /// The path of the key document at the application, such as `/keys`.
  final String keysPath;

  /// The weakest way of a data source's calls. The stricter of this and the
  /// app's `minimumTransport` setting applies.
  final PluxTransport minimumTransport;

  /// An HTTPS address of the application itself. A sealed call goes there
  /// when the gateway does not answer.
  final Uri? secondAddress;

  /// The decoded roots.
  ///
  /// Throws [PluxException] when a value of the configuration is wrong, so
  /// that a mistake is found at the start and not at the first call.
  Map<String, Uint8List> check() {
    Never bad(String what) => throw PluxException(
      PluxErrorCode.applicationSecurityMissing,
      'PluxConfig.application: $what',
    );
    if (application.isEmpty) bad('application is empty');
    if (!RegExp(r'^[a-z][a-z0-9-]{0,31}$').hasMatch(label)) {
      bad('label is lower case letters, digits and hyphens');
    }
    if (environment.isEmpty) bad('environment is empty');
    if (!keysPath.startsWith('/')) bad('keysPath starts with /');
    final second = secondAddress;
    if (second != null && (!second.isScheme('https') || second.host.isEmpty)) {
      bad('secondAddress is an https address');
    }
    if (roots.length != 2) bad('roots holds two keys');
    return {
      for (final e in roots.entries)
        e.key: switch (_point(e.value)) {
          final Uint8List p when isP256PublicKey(p) => p,
          _ => bad('root ${e.key} is no point of P-256 in base64'),
        },
    };
  }

  static Uint8List? _point(String s) {
    try {
      return base64.decode(base64.normalize(s));
    } on FormatException {
      return null;
    }
  }
}
