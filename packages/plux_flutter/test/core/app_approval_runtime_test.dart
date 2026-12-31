// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:plux_flutter/plux_flutter.dart';
import 'package:plux_flutter/src/core/runtime.dart';
import 'package:plux_flutter/src/security/device_keys.dart';
import 'package:plux_flutter/src/state/providers.dart';
import 'package:plux_flutter/src/sync/sync_engine.dart';

import '../sync/fake_device.dart';
import '../sync/fake_server.dart';

const _sca = '/plux.v1.ScaService';

/// The keys of a phone whose user has confirmed transactions before.
DeviceKeys _keys() =>
    FakeDeviceKeys()
      ..stored[scaKeyAlias(FakePluxServer.app, 'production')] = DeviceKey(
        alias: scaKeyAlias(FakePluxServer.app, 'production'),
        purpose: KeyPurpose.sca,
        publicKey: EcPublicKey(Uint8List(32), Uint8List(32)),
        storage: KeyStorage.tee,
      );

final class _Signer implements UserAuthSigner {
  @override
  Future<Uint8List> signWithUser(
    String alias,
    Uint8List data, {
    required String title,
    required String subtitle,
  }) async => Uint8List(64);
}

final class _Auth implements PluxAuthDelegate {
  String? token;

  @override
  bool get isAuthenticated => token != null;

  @override
  Future<String?> accessToken() async => token;

  @override
  Future<String?> refresh() async => null;

  @override
  void onLogout() => token = null;
}

void main() {
  final goldens = Goldens.load();
  final demo = goldens.bundles['loan-calculator/demo.pxb']!;
  final loans = goldens.bundles['loan-calculator/loans.pxb']!;
  final navigator = GlobalKey<NavigatorState>();

  late FakePluxServer server;
  late String dir;
  late _Auth auth;
  late List<(String, Map<String, Object?>)> calls;
  late bool waits;

  setUp(() async {
    server = await FakePluxServer.start();
    dir = Directory.systemTemp.createTempSync('plux_approval_rt').path;
    auth = _Auth();
    calls = [];
    waits = false;
    server.intercept = (req) async {
      final name = req.uri.path.split('/').last;
      if (!req.uri.path.startsWith(_sca) && name != 'ExchangeUserToken') {
        return false;
      }
      final body =
          jsonDecode(await utf8.decodeStream(req)) as Map<String, Object?>;
      calls.add((name, body));
      final reply = switch (name) {
        'ExchangeUserToken' => {
          'accessToken': 'utok',
          'expiresAt': '2100-01-01T00:00:00Z',
        },
        'GetAppApproval' when body['userToken'] == '' => {
          'asked': true,
          'userTokenRequired': true,
        },
        'GetAppApproval' when waits => {
          'asked': true,
          'approval': {
            'approvalId': 'ap-1',
            'challenge': base64.encode(Uint8List(32)),
            'transactionSummaryJcs': base64.encode(
              utf8.encode(
                '{"amount":"100.00","currency":"ETB","payee":"1000"}',
              ),
            ),
          },
        },
        'GetAppApproval' => {'asked': true},
        _ => <String, Object?>{},
      };
      if (name == 'AnswerAppApproval') waits = false;
      req.response
        ..headers.contentType = ContentType.json
        ..write(jsonEncode(reply));
      await req.response.close();
      return true;
    };
  });
  tearDown(() async {
    await Plux.dispose();
    await server.close();
    Directory(dir).deleteSync(recursive: true);
  });

  PluxRuntime rt() => Plux.container.read(pluxRuntimeProvider)!;
  List<String> names() => [for (final (name, _) in calls) name];

  /// Lets the sync isolate and the server answer in real time.
  Future<void> settle(WidgetTester tester, bool Function() done) async {
    for (var i = 0; i < 2000 && !done(); i++) {
      await tester.runAsync(
        () => Future<void>.delayed(const Duration(milliseconds: 10)),
      );
      await tester.pump(const Duration(milliseconds: 50));
    }
    expect(done(), isTrue, reason: '$calls');
  }

  Future<void> start(WidgetTester tester, {bool ussd = true}) async {
    server.release = FakeRelease(10, demo, {
      'loans': loans,
    }, ussd: ussd ? {'dial': '*847#', 'pages': <Object?>[]} : null);
    await tester.runAsync(
      () => Plux.initializeWith(
        PluxConfig(
          appId: FakePluxServer.app,
          endpoint: server.endpoint,
          rootKeys: [
            PluxPublicKey(
              keyId: server.keyId,
              algorithm: 'ed25519',
              role: 'targets',
              publicKey: server.publicKey,
            ),
          ],
          storageDirectory: dir,
          httpClient: http.Client.new,
          navigatorKey: navigator,
        ),
        RuntimeOverrides(
          credentials: MemoryCredentialStore.new,
          configSecrets: MemorySecretStore.new,
          deviceKeys: _keys,
          attestation: FakeAttestation.new,
          userAuthSigner: _Signer.new,
          healthyAfter: const Duration(hours: 1),
        ),
      ),
    );
    await tester.pumpWidget(
      MaterialApp(navigatorKey: navigator, home: const Text('the app')),
    );
  }

  void resume() {
    rt()
      ..didChangeAppLifecycleState(AppLifecycleState.paused)
      ..didChangeAppLifecycleState(AppLifecycleState.resumed);
  }

  testWidgets(
    'what the user started by phone is shown when they sign in, when the app '
    'comes back and when its notification arrives, and signing out ends it '
    '[USSD-028]',
    (tester) async {
      await start(tester);
      expect(calls, isEmpty, reason: 'nobody is signed in');

      waits = true;
      auth.token = 'host-token';
      Plux.setAuthDelegate(auth);
      await settle(tester, () => find.text('Confirm').evaluate().isNotEmpty);
      expect(find.textContaining('100.00'), findsWidgets);
      expect(names(), [
        'GetAppApproval',
        'ExchangeUserToken',
        'GetAppApproval',
      ]);
      expect(calls[1].$2['audience'], 'plux:approval');
      await tester.pumpAndSettle();
      await tester.tap(find.text('Confirm'));
      await settle(tester, () => names().contains('AnswerAppApproval'));
      expect(calls.last.$2['approve'], isTrue);
      expect(calls.last.$2['userToken'], 'utok');

      calls.clear();
      resume();
      await settle(tester, () => names().contains('GetAppApproval'));
      await tester.pumpAndSettle();
      expect(find.text('Confirm'), findsNothing);

      calls.clear();
      waits = true;
      final push = {'plux': 'approval', 'app': FakePluxServer.app};
      expect(await Plux.handlePushPayload(push), isTrue);
      await settle(tester, () => find.text('Cancel').evaluate().isNotEmpty);
      await tester.pumpAndSettle();
      await tester.tap(find.text('Cancel'));
      await settle(tester, () => names().contains('AnswerAppApproval'));
      expect(calls.last.$2['approve'], isFalse);
      expect(await Plux.handleSilentPush({...push, 'app': 'another'}), isFalse);

      calls.clear();
      await tester.runAsync(() => rt().logout());
      await settle(tester, () => names().contains('EndAppApprovals'));
      resume();
      await tester.pumpAndSettle();
      expect(names(), ['EndAppApprovals']);
    },
  );

  testWidgets('an app without a code to dial asks nothing [USSD-028]', (
    tester,
  ) async {
    await start(tester, ussd: false);
    auth.token = 'host-token';
    Plux.setAuthDelegate(auth);
    resume();
    await tester.runAsync(() => rt().logout());
    await tester.runAsync(
      () => Future<void>.delayed(const Duration(milliseconds: 300)),
    );
    await tester.pumpAndSettle();
    expect(calls, isEmpty);
  });
}
