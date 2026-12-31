// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'dart:convert';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/src/core/features.dart';
import 'package:plux_flutter/src/platform/pinned_http.dart';
import 'package:plux_flutter/src/platform/platform_services.dart';
import 'package:plux_flutter/src/security/pins.dart';
import 'package:plux_flutter/src/sync/api_client.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  const channel = MethodChannel('dev.plux/runtime');
  const secretsChannel = MethodChannel('dev.plux/secrets');
  final messenger =
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
  final secrets = <String, String>{};
  final asked = <String>[];
  String? directory = '/data/plux';

  setUp(() {
    secrets.clear();
    directory = '/data/plux';
    asked.clear();
    for (final c in [channel, secretsChannel]) {
      messenger.setMockMethodCallHandler(c, (call) async {
        asked.add('${c.name} ${call.method}');
        final args = (call.arguments as Map<Object?, Object?>?) ?? const {};
        final name = args['name'] as String?;
        return switch (call.method) {
          'storageDirectory' => directory,
          'secretRead' => secrets[name],
          'secretWrite' => secrets[name!] = args['value']! as String,
          'secretDelete' => secrets.remove(name),
          _ => throw MissingPluginException(call.method),
        };
      });
    }
  });
  tearDown(() {
    messenger
      ..setMockMethodCallHandler(channel, null)
      ..setMockMethodCallHandler(secretsChannel, null);
  });

  // Android's main thread lays out the window while an app starts; a secret
  // asked for there waited 87 ms on a Galaxy A34.
  test('the secrets have a channel of their own on Android, and the '
      "runtime's on iOS [NFR-001]", () async {
    const store = PlatformSecretStore();
    await store.write('a', 'b');
    expect(await store.read('a'), 'b');
    await store.delete('a');
    debugDefaultTargetPlatformOverride = TargetPlatform.iOS;
    try {
      expect(await store.read('a'), isNull);
    } finally {
      debugDefaultTargetPlatformOverride = null;
    }
    expect(asked, [
      'dev.plux/secrets secretWrite',
      'dev.plux/secrets secretRead',
      'dev.plux/secrets secretDelete',
      'dev.plux/runtime secretRead',
    ]);
  });

  test(
    'the device credential is stored and read through the platform [SEC-092]',
    () async {
      const store = PlatformCredentialStore('device.app.production');
      expect(await store.read(), isNull);
      await store.write(const DeviceCredential('d1', 'jkt-x'));
      expect(jsonDecode(secrets['device.app.production']!), {
        'deviceId': 'd1',
        'jkt': 'jkt-x',
      });
      final back = await store.read();
      expect((back!.deviceId, back.jkt), ('d1', 'jkt-x'));
      secrets['device.app.production'] = jsonEncode({
        'deviceId': 'd1',
        'secret': 'plux_dsec_x',
      });
      expect(
        await store.read(),
        isNull,
        reason: 'a credential with a secret and no key is from before DPoP',
      );
      secrets['device.app.production'] = 'not json';
      expect(
        await store.read(),
        isNull,
        reason: 'a damaged secret reads as none',
      );
      await store.clear();
      expect(secrets, isEmpty);
    },
  );

  test('the storage directory comes from the platform', () async {
    expect(await platformStorageDirectory(), '/data/plux');
    directory = null;
    await expectLater(platformStorageDirectory(), throwsA(anything));
  });

  test('off Android and iOS the HTTP client is dart:io [SYN-010]', () {
    final client = platformHttpClient();
    // dart:io behind the router that pins the domains an app lists
    // (SEC-042).
    expect(client, isA<DomainPinned>());
    client.close();
  });

  // Verifies: SEC-041.
  test('the Plux server is reached through the pinning router only over '
      'https [SEC-041]', () {
    final pins = PinSet([
      'AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=',
      'AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE=',
    ]);
    final secure = platformHttpClient(
      endpoint: Uri.parse('https://plux.example.com'),
      pins: pins,
    );
    expect(secure, isA<PinRoutingClient>());
    final local = platformHttpClient(
      endpoint: Uri.parse('http://localhost:8080'),
      pins: pins,
    );
    expect(local, isNot(isA<PinRoutingClient>()));
    secure.close();
    local.close();
  });

  test('required features: PXL and registry revisions [BND-008]', () {
    final f = RuntimeFeatures();
    expect(f.supports('pxl.v1'), isTrue);
    expect(f.supports('pxl.v2'), isFalse);
    expect(f.supports('widget.Text.v1'), isTrue);
    expect(f.supports('widget.Text.v99'), isFalse);
    expect(f.supports('widget.NoSuch.v1'), isFalse);
    expect(f.supports('type.EdgeInsets.v1'), isTrue);
    expect(f.supports('enum.Axis.v1'), isTrue);
    expect(f.supports('section.wasm.v1'), isFalse);
    expect(f.supports('widget.Text.v0'), isFalse);
    final some = RuntimeFeatures(canBuild: (t) => t != 'Text');
    expect(some.supports('widget.Text.v1'), isFalse);
    expect(some.supports('type.EdgeInsets.v1'), isTrue);
  });
}
