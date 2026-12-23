// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'dart:typed_data';

import 'package:e2e_native/src/host.dart';
import 'package:plux_components/plux_components.dart';
import 'package:plux_flutter/plux_flutter.dart';

/// The runtime's configuration from `--dart-define`s, with [host] as its one
/// registration point (HST-031):
///
/// | Define | Meaning | Default |
/// |---|---|---|
/// | `PLUX_ENDPOINT` | the server's base URL | `http://localhost:8080` |
/// | `PLUX_APP_ID` | the app's ID | none: required |
/// | `PLUX_ENVIRONMENT` | the environment key | `staging` |
/// | `PLUX_ROOT_KEYS` | `keyId:hex` public keys, comma-separated | none |
PluxConfig configFromEnvironment(NativeHost host) {
  const appId = String.fromEnvironment('PLUX_APP_ID');
  if (appId.isEmpty) {
    throw const FormatException(
      'PLUX_APP_ID is required: build with --dart-define=PLUX_APP_ID=<id>',
    );
  }
  const endpoint = String.fromEnvironment(
    'PLUX_ENDPOINT',
    defaultValue: 'http://localhost:8080',
  );
  const environment = String.fromEnvironment(
    'PLUX_ENVIRONMENT',
    defaultValue: 'staging',
  );
  const keys = String.fromEnvironment('PLUX_ROOT_KEYS');
  return PluxConfig(
    appId: appId,
    endpoint: Uri.parse(endpoint),
    environment: environment,
    rootKeys: parseRootKeys(keys),
    authDelegate: host,
    navigatorKey: host.navigatorKey,
    nativeRoutes: host.nativeRoutes,
    nativeSlots: host.nativeSlots,
    nativeActions: host.nativeActions,
    widgetPackages: const [PluxComponents()],
  );
}

/// The ed25519 targets keys of [list], `keyId:<64 hex digits>` each,
/// comma-separated. Throws [FormatException] for anything else.
List<PluxPublicKey> parseRootKeys(String list) => [
  for (final entry in list.split(','))
    if (entry.trim().isNotEmpty) _key(entry.trim()),
];

PluxPublicKey _key(String s) {
  final match = RegExp(r'^([^:]+):([0-9a-fA-F]{64})$').firstMatch(s);
  if (match == null) {
    throw FormatException('PLUX_ROOT_KEYS: expected keyId:<64 hex digits>', s);
  }
  final hex = match[2]!;
  return PluxPublicKey(
    keyId: match[1]!,
    algorithm: 'ed25519',
    role: 'targets',
    publicKey: Uint8List.fromList([
      for (var i = 0; i < 64; i += 2)
        int.parse(hex.substring(i, i + 2), radix: 16),
    ]),
  );
}
