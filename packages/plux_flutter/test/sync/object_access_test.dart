// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

// Who may download what (DEP-041, ADR-0117 "Who may download"): the files of
// a public release are asked for without credentials, every other stored
// object as this device, with its access token and a DPoP proof of that one
// GET (SEC-021). The proof and the token go to the configured server only,
// and what arrives is checked against its signed hash either way.

import 'dart:async';
import 'dart:io';
import 'dart:math';
import 'dart:typed_data';

import 'package:crypto/crypto.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:plux_flutter/src/data/gateway.dart';
import 'package:plux_flutter/src/errors/plux_exception.dart';
import 'package:plux_flutter/src/security/device_keys.dart';
import 'package:plux_flutter/src/security/software_keys.dart';
import 'package:plux_flutter/src/store/release_store.dart';
import 'package:plux_flutter/src/sync/api_client.dart';
import 'package:plux_flutter/src/sync/downloader.dart';
import 'package:plux_flutter/src/sync/sync_engine.dart';
import 'package:plux_flutter/src/sync/sync_event.dart';
import 'package:plux_flutter/src/verify/bundle_verifier.dart';

import 'confidential_support.dart';
import 'fake_device.dart';
import 'fake_server.dart';

void main() {
  final goldens = Goldens.load();
  final demo = goldens.bundles['loan-calculator/demo.pxb']!;
  final loans = goldens.bundles['loan-calculator/loans.pxb']!;
  final features = goldens.bundles['features/features.pxb']!;
  final tasks = goldens.bundles['features/tasks.pxb']!;
  final appDelta = goldens
      .deltas['compiled-loan-calculator/demo.pxb-to-features/features.pxb']!;

  String pathOf(String kind, String hash) =>
      '/v1/objects/$kind/${hash.substring(0, 2)}/$hash';

  final logoHash = sha256
      .convert(
        File(
          '../../schema/testdata/documents/loan-calculator/assets/images/logo.png',
        ).readAsBytesSync(),
      )
      .toString();
  final logoPath = pathOf('assets', logoHash);
  final demoPath = pathOf('bundles', Goldens.hashOf(demo));

  late FakePluxServer server;
  late String root;
  late http.Client client;
  late List<Duration> sleeps;
  late CredentialStore credentials;
  late DeviceKeys keys;

  setUp(() async {
    server = await FakePluxServer.start();
    server.release = FakeRelease(10, demo, {'loans': loans});
    root = Directory.systemTemp.createTempSync('plux_objects').path;
    client = http.Client();
    sleeps = [];
    credentials = MemoryCredentialStore();
    keys = FakeDeviceKeys();
  });
  tearDown(() async {
    client.close();
    await server.close();
    Directory(root).deleteSync(recursive: true);
  });

  SyncEngine engine({Future<void> Function(Duration)? sleep}) => SyncEngine(
    config: SyncConfig(
      appId: FakePluxServer.app,
      environment: FakePluxServer.environment,
      channel: FakePluxServer.channel,
      keys: [server.trustedKey],
      device: const DeviceInfo(
        platform: 'android',
        osVersion: '14',
        runtimeVersion: '0.1.0',
        hostBuild: '1',
      ),
      supportsFeature: (_) => true,
      verifierLimits: const VerifierLimits(maxDepth: 64, maxVisits: 1000000),
    ),
    store: ReleaseStore.open(root),
    api: PluxApiClient(client, server.endpoint),
    downloader: Downloader(
      client,
      sleep: sleep ?? (d) async => sleeps.add(d),
      random: Random(1),
    ),
    credentials: credentials,
    keys: keys,
    attestation: FakeAttestation(),
  );

  Future<SyncResult> sync({Future<void> Function(Duration)? sleep}) =>
      engine(sleep: sleep).run((_) {});

  /// The requests of the object at [path], in order.
  List<SeenObject> seen(String path) => [
    for (final r in server.objectRequests)
      if (r.path == path) r,
  ];

  void staged(SyncResult r) =>
      expect(r.outcome, SyncOutcome.staged, reason: '${r.error}');

  test('a public release is downloaded without credentials, each file asked '
      'for once, from a server old or new [DEP-041]', () async {
    staged(await sync());
    expect(server.objectRequests, isNotEmpty);
    expect(server.objectRequests.where((r) => r.asDevice), isEmpty);
    final paths = [for (final r in server.objectRequests) r.path];
    expect(paths.toSet().length, paths.length, reason: 'none asked twice');
  });

  test('an asset file that is not public is asked for once more as this '
      'device, with a proof of that GET and its token '
      '[AST-005] [DEP-041] [SEC-021]', () async {
    server.privateObjects.add(logoPath);
    staged(await sync());
    final asked = seen(logoPath);
    expect(asked.map((r) => r.asDevice), [false, true]);
    final proof = asked.last.claims;
    expect(proof['htm'], 'GET');
    expect(proof['htu'], server.endpoint.resolve(logoPath).toString());
    expect(proof['ath'], isNotNull);
    expect(server.objectRequests.where((r) => r.asDevice).map((r) => r.path), [
      logoPath,
    ], reason: 'what is public is not asked for with credentials');
    expect(
      ReleaseStore.open(root).hasObject(ObjectKind.assets, logoHash),
      isTrue,
    );
    expect(sleeps, isEmpty, reason: 'the first 404 is no failed attempt');
  });

  test("a confidential release's asset files are asked for as this device "
      'from the first request on [SEC-053] [DEP-041]', () async {
    keys = SoftwareDeviceKeys();
    server
      ..privateObjects.add(logoPath)
      ..release = FakeRelease(
        10,
        demo,
        {'loans': loans},
        sealed: SealedRelease.of({
          '': demo,
          'loans': loans,
        }, Uint8List.fromList([for (var i = 0; i < 32; i++) 200 - i])),
      );
    staged(await sync());
    expect(seen(logoPath).map((r) => r.asDevice), [true]);
    expect(
      server.objectRequests
          .where((r) => r.path.startsWith('/v1/objects/assets/'))
          .every((r) => r.asDevice),
      isTrue,
    );
  });

  test('a full bundle that is not public is asked for as this device by its '
      'signed hash [DEP-041] [SEC-021]', () async {
    server.privateObjects.add(demoPath);
    staged(await sync());
    expect(seen(demoPath).map((r) => r.asDevice), [false, true]);
  });

  test('a delta that is not served is replaced by the full bundle and never '
      'asked for with credentials [DEP-041] [SYN-011]', () async {
    staged(await sync());
    ReleaseStore.open(root).activate();
    server
      ..release = FakeRelease(11, features, {'tasks': tasks})
      ..addDelta(demo, features, appDelta)
      ..objectRequests.clear();
    final deltaPath = pathOf('deltas', sha256.convert(appDelta).toString());
    server.privateObjects.add(deltaPath);
    staged(await sync());
    expect(seen(deltaPath).map((r) => r.asDevice), [false]);
    expect(
      seen(pathOf('bundles', Goldens.hashOf(features))),
      hasLength(1),
      reason: 'the full bundle took its place',
    );
  });

  group('credentials stay with the configured server', () {
    late FakePluxServer elsewhere;
    setUp(() async => elsewhere = await FakePluxServer.start());
    tearDown(() => elsewhere.close());

    test('the manifest names another origin: it is asked without credentials, '
        'and the bundle it lacks comes from the configured server as this '
        'device [DEP-041] [SEC-021]', () async {
      server
        ..storage = elsewhere.endpoint
        ..privateObjects.add(demoPath);
      elsewhere.serveObject('bundles', loans, name: Goldens.hashOf(loans));
      staged(await sync());
      expect(elsewhere.objectRequests, hasLength(2));
      expect(elsewhere.objectRequests.where((r) => r.asDevice), isEmpty);
      expect(elsewhere.credentialsSeen, isEmpty);
      expect(
        server.objectRequests.where((r) => r.path == demoPath).single.claims,
        containsPair('htu', server.endpoint.resolve(demoPath).toString()),
      );
    });

    test('a request with credentials follows no redirect [DEP-041] '
        '[SEC-021]', () async {
      elsewhere.serveObject('assets', Uint8List(0), name: logoHash);
      server
        ..privateObjects.add(logoPath)
        ..faults[logoPath] = [
          const StatusFault(404),
          StatusFault(
            302,
            headers: {
              'Location': elsewhere.endpoint.resolve(logoPath).toString(),
            },
          ),
        ];
      final r = await sync();
      expect(r.outcome, SyncOutcome.failed);
      expect(elsewhere.requests, isEmpty);
      expect(seen(logoPath), hasLength(2));
    });
  });

  test('every retry and every resume carries a proof of its own '
      '[SEC-021] [SYN-010]', () async {
    server
      ..privateObjects.add(logoPath)
      ..faults[logoPath] = [
        const StatusFault(404),
        const DropFault(20),
        const StatusFault(503),
      ];
    staged(await sync());
    final asked = seen(logoPath).skip(1).toList();
    expect(asked.map((r) => r.range), [null, 'bytes=20-', 'bytes=20-']);
    expect({for (final r in asked) r.claims['jti']}, hasLength(3));
    expect(server.tokensIssued, 1, reason: 'the token is reused');
    expect(sleeps, hasLength(2));
  });

  test("the server's nonce is taken once and kept for the requests after it "
      '[SEC-021]', () async {
    server
      ..privateObjects.addAll([logoPath, demoPath])
      ..objectNonce = 'n-1';
    staged(await sync());
    final asked = server.objectRequests.where((r) => r.asDevice).toList();
    // The bundles come first, then the assets their index lists.
    expect(asked.map((r) => r.path), [demoPath, demoPath, logoPath]);
    expect(asked.map((r) => r.claims['nonce']), [null, 'n-1', 'n-1']);
    expect(server.tokensIssued, 1, reason: 'a nonce is no reason to refresh');
  });

  test(
    'a nonce the server keeps asking for ends the download [SEC-021]',
    () async {
      const again = StatusFault(
        401,
        headers: {
          'WWW-Authenticate': 'DPoP error="use_dpop_nonce"',
          'DPoP-Nonce': 'n-2',
        },
      );
      server
        ..privateObjects.add(logoPath)
        ..faults[logoPath] = [const StatusFault(404), again, again];
      expect((await sync()).outcome, SyncOutcome.failed);
      expect(seen(logoPath), hasLength(3));
      expect(server.tokensIssued, 1);
      expect(sleeps, isEmpty);
    },
  );

  test('a refused token is replaced, and the request sent again with the new '
      'one [SEC-021]', () async {
    server
      ..privateObjects.addAll([logoPath, demoPath])
      ..tokenEndsAt = logoPath;
    staged(await sync());
    final asked = seen(logoPath).skip(1).toList();
    expect(asked, hasLength(2));
    expect(asked.first.token, isNot(asked.last.token));
    expect(asked.first.token, seen(demoPath).last.token);
    expect(server.tokensIssued, 2);
  });

  test('requests side by side that are refused with one token replace it '
      'once [SEC-021]', () async {
    final objects = engine().objects;
    final logo = (kind: ObjectKind.assets, hash: logoHash);
    final app = (kind: ObjectKind.bundles, hash: Goldens.hashOf(demo));
    final first = await objects.objectRequest(logo);
    final second = await objects.objectRequest(app);
    objects.objectAnswered(first, refused: true);
    final third = await objects.objectRequest(logo);
    objects.objectAnswered(second, refused: true);
    final fourth = await objects.objectRequest(app);
    expect(server.tokensIssued, 2);
    expect(fourth.token, third.token);
    expect(first.url, server.endpoint.resolve(logoPath));
    expect(second.url, server.endpoint.resolve(demoPath));
    for (final header in first.headers.values) {
      expect('$first', isNot(contains(header)), reason: 'never in a log');
    }
  });

  test('a download refused with a token a gateway call has already replaced '
      'keeps the new one [SEC-021] [SEC-030]', () async {
    final e = engine();
    final logo = (kind: ObjectKind.assets, hash: logoHash);
    final download = await e.objects.objectRequest(logo);
    server
      ..gatewayEnabled = true
      ..faults['/plux.v1.GatewayService/Call'] = [
        const StatusFault(401, code: 'unauthenticated'),
      ];
    await e.gateway.call(
      GatewayRequest(
        upstream: 'ledger',
        operation: '',
        method: 'GET',
        path: '/balance',
        headers: const {},
        body: null,
        maxRequestBytes: 1024,
        maxResponseBytes: 1024,
        timeout: const Duration(seconds: 10),
      ),
    );
    expect(server.tokensIssued, 2);
    e.objects.objectAnswered(download, refused: true);
    await e.objects.objectRequest(logo);
    expect(server.tokensIssued, 2);
  });

  test('a token refused again after the refresh ends the download '
      '[SEC-021]', () async {
    const refused = StatusFault(
      401,
      headers: {'WWW-Authenticate': 'DPoP error="invalid_token"'},
    );
    server
      ..privateObjects.add(logoPath)
      ..faults[logoPath] = [const StatusFault(404), refused, refused];
    expect((await sync()).outcome, SyncOutcome.failed);
    expect(seen(logoPath), hasLength(3));
    expect(server.tokensIssued, 2);
  });

  test('a spent allowance is waited for as long as the server says, and is '
      'no failed attempt [DEP-041] [SYN-010]', () async {
    const spent = StatusFault(429, retryAfter: '60');
    server
      ..privateObjects.add(logoPath)
      ..faults[logoPath] = [
        const StatusFault(404),
        for (var i = 0; i < 7; i++) spent,
      ];
    staged(await sync());
    expect(sleeps, List.filled(7, const Duration(seconds: 60)));
    expect(
      7,
      greaterThan(const RetryPolicy().attempts),
      reason: 'more waits than attempts',
    );
  });

  test('the waits for the allowance end after a bounded number [DEP-041] '
      '[SYN-010]', () async {
    const spent = StatusFault(429, retryAfter: '60');
    server
      ..privateObjects.add(logoPath)
      ..faults[logoPath] = [
        const StatusFault(404),
        for (var i = 0; i < 100; i++) spent,
      ];
    expect((await sync()).outcome, SyncOutcome.failed);
    expect(sleeps, hasLength(const RetryPolicy().waits));
  });

  test('waits that are cancelled end at once, and so does every later one '
      '[DEP-041]', () async {
    final waits = DownloadWaits();
    server
      ..privateObjects.add(logoPath)
      ..faults[logoPath] = [
        const StatusFault(404),
        const StatusFault(429, retryAfter: '300'),
      ];
    final waiting = Completer<void>();
    final result = sync(
      sleep: (d) {
        waiting.complete();
        return waits.sleep(d);
      },
    );
    await waiting.future;
    waits.cancel();
    final r = await result.timeout(const Duration(seconds: 10));
    expect(r.outcome, SyncOutcome.failed);
    expect(seen(logoPath), hasLength(2), reason: 'nothing is sent after it');
    await expectLater(
      waits.sleep(const Duration(minutes: 5)),
      throwsA(isA<DownloadCancelled>()),
    );
  });

  test('a 404 to a request with credentials is final [DEP-041]', () async {
    server
      ..privateObjects.add(logoPath)
      ..deniedObjects.add(logoPath);
    final r = await sync();
    expect(r.outcome, SyncOutcome.failed);
    expect(seen(logoPath).map((r) => r.asDevice), [false, true]);
    expect(sleeps, isEmpty);
  });

  test('an asset file served to the device is checked against its signed hash '
      '[DEP-041] [AST-001] [SEC-052]', () async {
    server
      ..privateObjects.add(logoPath)
      ..faults[logoPath] = [const StatusFault(404), const CorruptFault()];
    final r = await sync();
    expect(r.error?.code, PluxErrorCode.assetHashMismatch);
    expect(seen(logoPath).map((r) => r.asDevice), [false, true]);
    final store = ReleaseStore.open(root);
    expect(store.hasObject(ObjectKind.assets, logoHash), isFalse);
    expect(store.pointer.staged, isNull);
  });

  test('a bundle served to the device is checked against its signed hash '
      '[DEP-041] [SEC-052]', () async {
    server
      ..privateObjects.add(demoPath)
      ..faults[demoPath] = [const StatusFault(404), const CorruptFault()];
    final r = await sync();
    expect(r.outcome, SyncOutcome.failed);
    expect(seen(demoPath).map((r) => r.asDevice), [false, true]);
    final store = ReleaseStore.open(root);
    expect(store.hasObject(ObjectKind.bundles, Goldens.hashOf(demo)), isFalse);
    expect(store.pointer.staged, isNull);
  });

  test(
    'a failed download names neither the token nor the proof [SEC-021]',
    () async {
      server
        ..privateObjects.add(logoPath)
        ..deniedObjects.add(logoPath);
      final r = await sync();
      final sent = seen(logoPath).last;
      final said = '${r.error} ${r.error?.message} ${r.error?.details}';
      expect(said, contains(logoHash));
      expect(said, isNot(contains(sent.token)));
      expect(said, isNot(contains(sent.proof)));
    },
  );
}
