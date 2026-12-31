// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

// ignore_for_file: implementation_imports, avoid_print

/// What only a real phone can prove: keys in secure hardware, the hints, the
/// native keypad of a secret and the stores of the platform.
///
/// `flutter test integration_test/hardware_test.dart -d <phone>`; it prints
/// one line `PHONE <name> <value>` for each measurement.
// Verifies: SEC-034, SEC-110, SEC-112, SEC-113, SEC-037, STA-003, NFR-001.
library;

import 'dart:async';
import 'dart:convert';
import 'dart:isolate';

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';
import 'package:plux_flutter/src/native/plux_native.dart';
import 'package:plux_flutter/src/platform/platform_services.dart';
import 'package:plux_flutter/src/sealed/hpke.dart';
import 'package:plux_flutter/src/sealed/phone_hints.dart';
import 'package:plux_flutter/src/secure/secret_input.dart';
import 'package:plux_flutter/src/security/device_keys.dart';
import 'package:plux_flutter/src/security/p256.dart';
import 'package:plux_flutter/src/security/software_keys.dart';

void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();
  const keys = PlatformDeviceKeys();
  const alias = 'plux.test.request';

  tearDown(() => keys.delete(alias));

  testWidgets('a request key is made, attested and used in secure hardware', (
    tester,
  ) async {
    final challenge = Uint8List.fromList(List.generate(32, (i) => i));
    final made = Stopwatch()..start();
    final key = await keys.create(alias, KeyPurpose.dpop, challenge: challenge);
    print('PHONE key.create ${made.elapsedMilliseconds} ms');
    print('PHONE key.storage ${key.storage.wireName}');
    print('PHONE key.chain ${key.attestationChain.length}');
    expect(key.storage, isNot(KeyStorage.software));
    expect(key.attestationChain.length, greaterThan(1));

    final data = utf8.encode('a pass');
    final signature = await keys.sign(alias, data);
    final point = Uint8List.fromList([
      4,
      ...key.publicKey.x,
      ...key.publicKey.y,
    ]);
    expect(p256Verify(point, data, signature), isTrue);
    final watch = Stopwatch()..start();
    for (var i = 0; i < 20; i++) {
      await keys.sign(alias, data);
    }
    print('PHONE key.sign ${watch.elapsedMilliseconds / 20} ms');
  });

  testWidgets('the native agreement of a sealed call gives what the receiver '
      'computes', (tester) async {
    final receiver = SoftwareDeviceKeys();
    final key = await receiver.create('app', KeyPurpose.agreement);
    final point = Uint8List.fromList([
      4,
      ...key.publicKey.x,
      ...key.publicKey.y,
    ]);
    final watch = Stopwatch()..start();
    for (var i = 0; i < 20; i++) {
      final made = await const PlatformEncapsulation().agree(point);
      final peer = EcPublicKey(
        Uint8List.sublistView(made.enc, 1, 33),
        Uint8List.sublistView(made.enc, 33, 65),
      );
      if (i == 0) expect(await receiver.agree('app', peer), made.dh);
    }
    print('PHONE seal.agree ${watch.elapsedMilliseconds / 20} ms');
  });

  testWidgets('the hints answer', (tester) async {
    final hints = await readPhoneHints(PluxPhoneHint.values.toSet());
    print('PHONE hints ${jsonEncode(hints)}');
    // Android tells an app only of a second display, never of a recording, so
    // `screen` may be unknown there; iOS knows only `screen` (SEC-113).
    final silent = defaultTargetPlatform == TargetPlatform.android
        ? {'screen'}
        : {'call', 'remote'};
    for (final MapEntry(:key, :value) in hints.entries) {
      if (!silent.contains(key)) expect(value, isNot('unknown'), reason: key);
    }
  });

  testWidgets('the secret store keeps and forgets', (tester) async {
    const store = PlatformSecretStore();
    await store.write('plux.test.secret', 'kept');
    expect(await store.read('plux.test.secret'), 'kept');
    await store.delete('plux.test.secret');
    expect(await store.read('plux.test.secret'), isNull);
  });

  // The plugin serves the secrets beside the main thread; another engine or
  // isolate asks at the same time (NFR-001).
  testWidgets('the secret store answers two isolates at once', (tester) async {
    final token = RootIsolateToken.instance!;
    Future<int> rounds(String own) => Isolate.run(() async {
      BackgroundIsolateBinaryMessenger.ensureInitialized(token);
      const store = PlatformSecretStore();
      var right = 0;
      for (var i = 0; i < 25; i++) {
        await store.write('test.shared', 'shared');
        await store.write(own, '$own $i');
        if (await store.read(own) == '$own $i' &&
            await store.read('test.shared') == 'shared') {
          right++;
        }
      }
      await store.delete(own);
      return right;
    });
    expect(await Future.wait([rounds('test.one'), rounds('test.two')]), [
      25,
      25,
    ]);
    const store = PlatformSecretStore();
    await store.delete('test.shared');
    expect(await store.read('test.one'), isNull);
  });

  testWidgets('Dart knows the storage directory without asking for it', (
    tester,
  ) async {
    final handed = nativeStorageDirectory();
    expect(handed, isNotNull);
    expect(
      utf8.decode(handed!),
      await const MethodChannel('dev.plux/runtime')
          .invokeMethod<String>('storageDirectory'),
    );
    expect(await platformStorageDirectory(), utf8.decode(handed));
  });

  testWidgets('the keypad seals what was typed and tells Dart only how many '
      'digits', (tester) async {
    await keys.create(alias, KeyPurpose.dpop);
    // The application's key of schema/testdata/sealed/session.json.
    const receiver =
        'BNKn9axqRxsw2bEGMplcOjRyHylgd0eDmd2qYFHd6hVJGMsNayMrkFwQ8zfNdvgSZkZB'
        'GvobQEwikOQw1UhjfiA=';
    final counts = <int>[];
    final sealed = Completer<String>();
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: SizedBox(
            height: 400,
            child: SecretInputView(
              purpose: 'sign_in',
              subject: 'AVq9f1zFei3ZS3WQ8ErYCEJzkF7jPsXOvq5iJ2qX-GI',
              nonce: 'KVPgkpoLHwnQGwORBtVfhhXieCbQuzqH3K8b05j6b_E',
              party: '',
              minLength: 6,
              maxLength: 6,
              receiver: () async => SecretReceiver(
                label: 'example',
                application: 'app_example',
                environment: 'test',
                keyId: 'pin-1',
                public: base64.decode(receiver),
                requestKeyAlias: alias,
                time: DateTime.now().toUtc(),
              ),
              onSealed: sealed.complete,
              onFailed: sealed.completeError,
              onChanged: counts.add,
            ),
          ),
        ),
      ),
    );
    await tester.pumpAndSettle(const Duration(milliseconds: 300));
    await Future<void>.delayed(const Duration(seconds: 1));
    final pad = tester.getRect(find.byType(SecretInputView));
    // 1 to 6: the two upper rows of three.
    for (var i = 0; i < 6; i++) {
      await tester.tapAt(
        Offset(
          pad.left + pad.width * (i % 3 + 0.5) / 3,
          pad.top + pad.height * (i ~/ 3 + 0.5) / 4,
        ),
      );
      await Future<void>.delayed(const Duration(milliseconds: 150));
    }
    final envelope = await sealed.future.timeout(const Duration(seconds: 10));
    expect(counts, containsAllInOrder([1, 2, 3, 4, 5]));
    expect(envelope, isNot(contains('123456')));
    // The host opens it (docs/plans/readiness, proof on the phone).
    print('PHONE secret $envelope');
  });
}
