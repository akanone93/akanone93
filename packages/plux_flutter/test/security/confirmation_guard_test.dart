// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/src/security/confirmation_guard.dart';
import 'package:plux_flutter/src/security/device_keys.dart';
import 'package:plux_flutter/src/security/software_keys.dart';

// Verifies: SEC-093, SEC-028.
void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  const channel = MethodChannel('dev.plux/runtime');
  final messenger =
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
  final calls = <(String, Object?)>[];

  void answer(Object? Function(MethodCall call) reply) =>
      messenger.setMockMethodCallHandler(channel, (call) async {
        calls.add((call.method, call.arguments));
        return reply(call);
      });

  setUp(calls.clear);
  tearDown(() => messenger.setMockMethodCallHandler(channel, null));

  test('watches from start to stop and tells what the platform says', () async {
    var watched = false;
    answer((c) => c.method == 'confirmationWatched' ? watched : null);
    const guard = PlatformConfirmationGuard();
    await guard.start();
    expect(await guard.watched(), isFalse);
    watched = true;
    expect(await guard.watched(), isTrue);
    await guard.stop();
    expect(calls.map((c) => c.$1), [
      'confirmationGuard',
      'confirmationWatched',
      'confirmationWatched',
      'confirmationGuard',
    ]);
    expect(calls.first.$2, {'enabled': true});
    expect(calls.last.$2, {'enabled': false});
  });

  test('counts a platform that does not answer as watched', () async {
    const guard = PlatformConfirmationGuard();
    await guard.start();
    expect(await guard.watched(), isTrue);
    answer((_) => throw PlatformException(code: 'PLUX_PLATFORM'));
    await guard.start();
    expect(await guard.watched(), isTrue);
    await guard.stop();
  });

  test('reads the public key with the proof of the hardware', () async {
    Object? key = {
      'x': Uint8List(32)..[31] = 1,
      'y': Uint8List(32)..[31] = 2,
      'storage': 'tee',
      'chain': [
        Uint8List.fromList([48, 1]),
        Uint8List.fromList([48, 2]),
      ],
    };
    answer((_) => key);
    const keys = PlatformDeviceKeys();
    final read = (await keys.confirmationKey('plux.sca.ab'))!;
    expect(read.certificates, hasLength(2));
    expect(read.storage, KeyStorage.tee);
    expect(read.publicKey.jwk['crv'], 'P-256');
    expect(calls.last.$2, {'alias': 'plux.sca.ab', 'chain': true});
    key = null;
    expect(await keys.confirmationKey('plux.sca.ab'), isNull);
    expect(await keys.attestationOf('plux.sca.ab'), isEmpty);
  });

  test('has no certificates where the keys have none', () async {
    final read = (await SoftwareScaKeys().confirmationKey('sca'))!;
    expect(read.certificates, isEmpty);
  });
}
