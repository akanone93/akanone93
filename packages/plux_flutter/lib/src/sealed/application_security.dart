// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// What the host app is built with to reach the application behind the
/// gateway directly (SEC-033, SEC-034, ADR-0150).
library;

import 'dart:convert';
import 'dart:typed_data';

import 'package:plux_flutter/src/errors/plux_exception.dart';
import 'package:plux_flutter/src/sealed/phone_hints.dart';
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
    this.requestKey = false,
    this.session,
    this.permittedReleases,
    this.hints = const {},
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

  /// Whether each pass is signed with a key of its own in secure hardware
  /// (SEC-110).
  final bool requestKey;

  /// The user's session with the application (SEC-111), or null when the
  /// application has none.
  final PluxApplicationSession? session;

  /// Where the application's list of permitted plugin releases is (SEC-036),
  /// or null when every release of the Plux server is.
  final PluxPermittedReleases? permittedReleases;

  /// What each pass says about the phone (SEC-113): in its member `hints`,
  /// each as `yes`, `no` or `unknown`. Only name what the application reads.
  final Set<PluxPhoneHint> hints;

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
    if (permittedReleases case final list?
        when list.upstream.isEmpty || !list.path.startsWith('/')) {
      bad('permittedReleases names an upstream and a path that starts with /');
    }
    if (session?._fault() case final fault?) bad('session: $fault');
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

/// Where the application's signed list of permitted plugin releases is: a
/// path of an upstream of the gateway (SEC-036).
final class PluxPermittedReleases {
  /// Creates the description.
  const PluxPermittedReleases({required this.upstream, required this.path});

  /// The upstream, as a data source names it.
  final String upstream;

  /// The path of the list, such as `/releases`.
  final String path;
}

/// The operations of the application that start, renew and end a session,
/// and where their answers hold it, each place a JSON Pointer (SEC-111).
final class PluxApplicationSession {
  /// Creates the configuration.
  const PluxApplicationSession({
    required this.start,
    required this.renew,
    required this.end,
    this.token = '/token',
    this.expiresAt = '/expiresAt',
    this.person,
    this.role,
    this.attributes = const {},
    this.endedCodes = const {},
  });

  /// The operations whose answer starts a session.
  final Set<String> start;

  /// The operation that gives the next token. It is called with an empty
  /// content.
  final String renew;

  /// The operation that ends the session.
  final String end;

  /// Where an answer holds the token. The runtime takes it out of the
  /// answer before a page gets the rest.
  final String token;

  /// Where an answer holds the token's end, an RFC 3339 instant.
  final String expiresAt;

  /// Where the answer of a start names the person, or null. Without it
  /// every start counts as another person.
  final String? person;

  /// Where an answer names the role, or null.
  final String? role;

  /// The attributes that pages read as `user.<name>`, each with its place.
  final Map<String, String> attributes;

  /// The codes with which the application refuses a call because the token
  /// is no longer valid: the runtime renews it once and repeats the call.
  final Set<String> endedCodes;

  String? _fault() {
    if (start.isEmpty || start.contains('') || renew.isEmpty || end.isEmpty) {
      return 'start, renew and end name operations';
    }
    if ({...start, renew, end}.length != start.length + 2) {
      return 'an operation has one meaning';
    }
    for (final p in [token, expiresAt, ?person, ?role, ...attributes.values]) {
      if (!p.startsWith('/') || p.length < 2) return '$p is no JSON Pointer';
    }
    return null;
  }
}

/// The public half of the key that signs a device's calls to the application
/// (SEC-110). The private half never leaves secure hardware.
final class PluxRequestKey {
  /// Creates the description.
  const PluxRequestKey({required this.publicKey, required this.thumbprint});

  /// The P-256 point, 65 bytes, uncompressed.
  final Uint8List publicKey;

  /// Its RFC 7638 thumbprint.
  final String thumbprint;
}
