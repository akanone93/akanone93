// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'dart:io';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:plux_flutter/src/control/control_snapshot.dart';
import 'package:plux_flutter/src/control/fbs/control_controlfbs_generated.dart'
    as fbs;
import 'package:plux_flutter/src/data/failure.dart';
import 'package:plux_flutter/src/data/gateway.dart';
import 'package:plux_flutter/src/errors/plux_exception.dart';
import 'package:plux_flutter/src/store/release_store.dart';
import 'package:plux_flutter/src/sync/api_client.dart';
import 'package:plux_flutter/src/sync/sync_engine.dart';
import 'package:plux_flutter/src/sync/sync_event.dart';
import 'package:plux_flutter/src/sync/sync_worker.dart';
import 'package:plux_flutter/src/verify/bundle_verifier.dart';

import '../control/control_support.dart';
import '../store/store_test_support.dart';
import 'fake_device.dart';
import 'fake_server.dart';

bool _all(String _) => true;

/// A worker over the store at [root] that talks to [server], and trusts
/// the key of [control] for control documents.
SyncWorkerConfig _config(
  FakePluxServer server,
  String root, [
  ControlFixture? control,
]) => SyncWorkerConfig(
  storeRoot: root,
  endpoint: server.endpoint,
  httpClient: http.Client.new,
  credentials: MemoryCredentialStore.new,
  deviceKeys: FakeDeviceKeys.new,
  attestation: FakeAttestation.new,
  sync: SyncConfig(
    appId: FakePluxServer.app,
    environment: FakePluxServer.environment,
    channel: FakePluxServer.channel,
    keys: [server.trustedKey, ?control?.trusted()],
    device: const DeviceInfo(
      platform: 'android',
      osVersion: '14',
      runtimeVersion: '0.1.0',
      hostBuild: '1',
    ),
    supportsFeature: _all,
    verifierLimits: const VerifierLimits(maxDepth: 64, maxVisits: 1000000),
  ),
  baseline: (_) async => null,
);

/// Makes [server] hold a sync: its release's bundle is not public, and the
/// device's allowance is spent for five minutes.
void _holdSync(FakePluxServer server) {
  final demo = Goldens.load().bundles['loan-calculator/demo.pxb']!;
  final path = server.serveObject('bundles', demo, name: Goldens.hashOf(demo));
  server
    ..release = FakeRelease(10, demo, const {})
    ..privateObjects.add(path)
    ..faults[path] = [
      const StatusFault(404),
      const StatusFault(429, retryAfter: '300'),
    ];
}

/// Completes once the sync of [server] is held.
Future<void> _held(FakePluxServer server) async {
  while (server.objectRequests.length < 2) {
    await Future<void>.delayed(const Duration(milliseconds: 5));
  }
}

GatewayRequest _balance() => GatewayRequest(
  upstream: 'ledger',
  operation: '',
  method: 'GET',
  path: '/balance',
  headers: const {},
  body: null,
  maxRequestBytes: 1024,
  maxResponseBytes: 1024,
  timeout: const Duration(seconds: 10),
);

const _callPath = '/plux.v1.GatewayService/Call';

void main() {
  // The platform's HTTP client starts slowly the first time in a process
  // (234 ms on a Galaxy A34), and Plux.initialize waited for it because the
  // isolate made it before answering; nothing in the launch needs it.
  test('the sync isolate makes its HTTP client at its first request, not at its start [NFR-001]', () async {
    final root = Directory.systemTemp.createTempSync('plux_lazy_client').path;
    final worker = await SyncWorker.start(
      SyncWorkerConfig(
        storeRoot: root,
        endpoint: Uri.parse('http://127.0.0.1:9'),
        httpClient: () => throw StateError('no client yet'),
        credentials: MemoryCredentialStore.new,
        deviceKeys: FakeDeviceKeys.new,
        attestation: FakeAttestation.new,
        sync: SyncConfig(
          appId: FakePluxServer.app,
          environment: FakePluxServer.environment,
          channel: FakePluxServer.channel,
          keys: const [],
          device: const DeviceInfo(
            platform: 'android',
            osVersion: '14',
            runtimeVersion: '0.1.0',
            hostBuild: '1',
          ),
          supportsFeature: _all,
          verifierLimits: const VerifierLimits(maxDepth: 64, maxVisits: 1000),
        ),
        baseline: (_) async => null,
      ),
    ).timeout(const Duration(seconds: 10));
    try {
      expect((await worker.beginLaunch()).active, isNull);
      final r = await worker.sync((_) {});
      expect(
        r.outcome,
        SyncOutcome.failed,
        reason: 'the request made the client',
      );
    } finally {
      await worker.close();
    }
  });

  test('syncs on a background isolate that owns every store write [SYN-010] [SYN-002]', () async {
    final goldens = Goldens.load();
    final server = await FakePluxServer.start();
    final root = Directory.systemTemp.createTempSync('plux_worker').path;
    server.release = FakeRelease(
      10,
      goldens.bundles['loan-calculator/demo.pxb']!,
      {'loans': goldens.bundles['loan-calculator/loans.pxb']!},
    );
    final worker = await SyncWorker.start(
      SyncWorkerConfig(
        storeRoot: root,
        endpoint: server.endpoint,
        httpClient: http.Client.new,
        credentials: MemoryCredentialStore.new,
        deviceKeys: FakeDeviceKeys.new,
        attestation: FakeAttestation.new,
        sync: SyncConfig(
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
          supportsFeature: _all,
          verifierLimits: const VerifierLimits(
            maxDepth: 64,
            maxVisits: 1000000,
          ),
        ),
        baseline: (_) async => null,
      ),
    );
    try {
      final events = <SyncEvent>[];
      final a = worker.sync(events.add);
      final b = worker.sync(events.add);
      expect(identical(a, b), isTrue, reason: 'a sync in progress is joined');
      final r = await a;
      expect(r.outcome, SyncOutcome.staged, reason: '${r.error}');
      expect(events.whereType<SyncStaged>().single.sequence, 10);
      expect(await worker.importBaseline(), isNull);
      expect((await worker.activate()).active, 10);
      expect(checkComplete(root), 10);
      expect((await worker.beginLaunch()).active, 10);
      await worker.markHealthy();
      await worker.recordFailure();
      await worker.collectGarbage();
      expect(
        (await worker.revert()).active,
        10,
        reason: 'nothing to go back to',
      );
      expect(
        (await worker.activate()).active,
        10,
        reason: 'nothing is staged, so nothing changes',
      );
    } finally {
      await worker.close();
      await server.close();
      Directory(root).deleteSync(recursive: true);
    }
  });

  test('closing waits for the commands sent before it, so no platform call '
      'is left without its isolate [SYN-010]', () async {
    final goldens = Goldens.load();
    final server = await FakePluxServer.start();
    final root = Directory.systemTemp.createTempSync('plux_worker').path;
    server.release = FakeRelease(
      10,
      goldens.bundles['loan-calculator/demo.pxb']!,
      {'loans': goldens.bundles['loan-calculator/loans.pxb']!},
    );
    final worker = await SyncWorker.start(
      SyncWorkerConfig(
        storeRoot: root,
        endpoint: server.endpoint,
        httpClient: http.Client.new,
        credentials: MemoryCredentialStore.new,
        deviceKeys: FakeDeviceKeys.new,
        attestation: FakeAttestation.new,
        sync: SyncConfig(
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
          supportsFeature: _all,
          verifierLimits: const VerifierLimits(
            maxDepth: 64,
            maxVisits: 1000000,
          ),
        ),
        baseline: (_) async => null,
      ),
    );
    try {
      // A sync in flight when the runtime is disposed ends with its
      // answer; the isolate exits only afterwards.
      final run = worker.sync((_) {});
      await worker.close();
      final r = await run.timeout(const Duration(seconds: 10));
      expect(r.outcome, SyncOutcome.staged, reason: '${r.error}');
    } finally {
      await server.close();
      Directory(root).deleteSync(recursive: true);
    }
  });

  test('closing gives up a sync whose download waits for the allowance '
      '[SYN-010] [DEP-041]', () async {
    final goldens = Goldens.load();
    final server = await FakePluxServer.start();
    final root = Directory.systemTemp.createTempSync('plux_worker').path;
    final demo = goldens.bundles['loan-calculator/demo.pxb']!;
    final path = server.serveObject(
      'bundles',
      demo,
      name: Goldens.hashOf(demo),
    );
    server
      ..release = FakeRelease(10, demo, const {})
      ..privateObjects.add(path)
      ..faults[path] = [
        const StatusFault(404),
        const StatusFault(429, retryAfter: '300'),
      ];
    final worker = await SyncWorker.start(_config(server, root));
    try {
      final run = worker.sync((_) {});
      while (server.objectRequests.length < 2) {
        await Future<void>.delayed(const Duration(milliseconds: 5));
      }
      final closing = Stopwatch()..start();
      await worker.close(grace: const Duration(seconds: 60));
      expect(closing.elapsed, lessThan(const Duration(seconds: 30)));
      final r = await run.timeout(const Duration(seconds: 10));
      expect(r.outcome, SyncOutcome.failed);
      expect(server.objectRequests, hasLength(2));
    } finally {
      await server.close();
      Directory(root).deleteSync(recursive: true);
    }
  });

  test(
    'gives a download on another isolate the two headers of each request, '
    'and what kept it from them as a typed failure [DEP-041] [SEC-021]',
    () async {
      final server = await FakePluxServer.start();
      final root = Directory.systemTemp.createTempSync('plux_worker').path;
      final worker = await SyncWorker.start(_config(server, root));
      final object = (kind: ObjectKind.assets, hash: 'ab' * 32);
      try {
        final first = await worker.objectRequest(object);
        expect(
          first.url,
          server.endpoint.resolve('v1/objects/assets/ab/${'ab' * 32}'),
        );
        expect(first.headers.keys, ['Authorization', 'DPoP']);
        worker.objectAnswered(first, nonce: 'n-1', refused: true);
        final second = await worker.objectRequest(object);
        expect(second.headers['DPoP'], isNot(first.headers['DPoP']));
        expect(server.tokensIssued, 2, reason: 'the refused token is replaced');
        worker.objectAnswered(second, refused: true);
        const down = StatusFault(500);
        server.faults['/plux.v1.TokenService/RefreshDeviceToken'] = [down];
        await expectLater(
          worker.objectRequest(object),
          throwsA(isA<ApiError>().having((e) => e.status, 'status', 500)),
        );
      } finally {
        await worker.close();
        await server.close();
        Directory(root).deleteSync(recursive: true);
      }
    },
  );

  test('a download elsewhere gets its headers while a sync waits for the '
      'allowance [AST-005] [DEP-041]', () async {
    final goldens = Goldens.load();
    final server = await FakePluxServer.start();
    final root = Directory.systemTemp.createTempSync('plux_worker').path;
    final demo = goldens.bundles['loan-calculator/demo.pxb']!;
    final path = server.serveObject(
      'bundles',
      demo,
      name: Goldens.hashOf(demo),
    );
    server
      ..release = FakeRelease(10, demo, const {})
      ..privateObjects.add(path)
      ..faults[path] = [
        const StatusFault(404),
        const StatusFault(429, retryAfter: '300'),
      ];
    final worker = await SyncWorker.start(_config(server, root));
    try {
      final run = worker.sync((_) {});
      while (server.objectRequests.length < 2) {
        await Future<void>.delayed(const Duration(milliseconds: 5));
      }
      final request = await worker
          .objectRequest((kind: ObjectKind.assets, hash: 'ab' * 32))
          .timeout(const Duration(seconds: 20));
      expect(request.headers.keys, ['Authorization', 'DPoP']);
      expect(server.tokensIssued, 1, reason: "the sync's token is shared");
      await worker.close(grace: const Duration(seconds: 60));
      expect((await run).outcome, SyncOutcome.failed);
    } finally {
      await server.close();
      Directory(root).deleteSync(recursive: true);
    }
  });

  group('while a sync waits for the allowance', () {
    late FakePluxServer server;
    late ControlFixture control;
    late String root;
    late SyncWorker worker;
    late Future<SyncResult> run;
    setUp(() async {
      server = await FakePluxServer.start();
      control = await ControlFixture.create();
      server
        ..gatewayEnabled = true
        ..liveValues = [
          {
            'key': 'limits.daily',
            'type': 'integer',
            'value': '5000',
            'strict': false,
          },
        ];
      _holdSync(server);
      root = Directory.systemTemp.createTempSync('plux_worker').path;
      worker = await SyncWorker.start(_config(server, root, control));
      run = worker.sync((_) {});
      await _held(server);
    });
    tearDown(() async {
      await worker.close();
      await server.close();
      Directory(root).deleteSync(recursive: true);
    });

    /// [answer] within a time no sync of these tests ends in.
    Future<T> soon<T>(Future<T> answer) =>
        answer.timeout(const Duration(seconds: 20));

    test("a page's gateway calls and live values are answered, with the "
        "sync's token [SEC-030] [DAT-094]", () async {
      final answers = await soon(
        Future.wait([worker.call(_balance()), worker.call(_balance())]),
      );
      expect(answers.map((r) => r.status), [200, 200]);
      final route = await soon(
        worker.route(
          const GatewayRouteRequest(
            upstream: 'ledger',
            operation: '',
            method: 'GET',
            path: '/stream',
          ),
        ),
      );
      expect(route.headers.keys, containsAll(['Authorization', 'DPoP']));
      expect((await soon(worker.read('limits.daily'))).value, 5000);
      expect(server.tokensIssued, 1);
      expect(server.registrations, 1);
      expect(server.objectRequests, hasLength(2), reason: 'still waiting');
    });

    test('a transaction gets its challenge and a server function its answer '
        '[SEC-027] [FN-020]', () async {
      // The fake server has neither: its refusals come back at once.
      final summary = Uint8List.fromList([123, 125]);
      await expectLater(
        soon(
          worker.challenge(
            dataSource: 'bank',
            operation: 'transfer',
            summaryJcs: summary,
          ),
        ),
        throwsA(isA<PluxException>()),
      );
      await expectLater(
        soon(
          worker.invocationChallenge(
            function: 'transfer',
            version: 1,
            input: summary,
            summaryJcs: summary,
          ),
        ),
        throwsA(isA<PluxException>()),
      );
      await expectLater(
        soon(
          worker.invoke(
            function: 'transfer',
            version: 1,
            input: summary,
            idempotencyKey: 'k-1',
          ),
        ),
        throwsA(isA<DataFailure>()),
      );
      expect(server.objectRequests, hasLength(2), reason: 'still waiting');
    });

    Future<void> killLoans(int version) => serveControl(
      server,
      control,
      version,
      switches: [killSwitch(fbs.SwitchScope.Plugin, 'loans')],
    );

    test('the control document is checked, also behind a re-attestation '
        'that waits [SYN-060] [NFR-024]', () async {
      await killLoans(1);
      final first = await soon(worker.control());
      expect(first.fresh, isTrue);
      expect(
        first.snapshot!.isOff(SwitchKind.plugin, 'loans', () => const {}),
        isTrue,
      );

      final attesting = worker.reattest();
      await killLoans(2);
      expect((await soon(worker.control())).snapshot!.version, 2);
      expect(server.objectRequests, hasLength(2), reason: 'still waiting');
      await worker.close();
      await soon(attesting);
    });

    test(
      "changes of the store's pointer are answered [SYN-004] [SYN-006]",
      () async {
        final p = await soon(worker.recordFailure());
        expect(p.active, isNull, reason: 'nothing is on trial');
        expect(
          (await soon(worker.activate())).active,
          isNull,
          reason: 'nothing is staged, so nothing changes',
        );
        expect((await soon(worker.markHealthy())).staged, isNull);
        expect((await soon(worker.revert())).active, isNull);
        expect(server.objectRequests, hasLength(2), reason: 'still waiting');
      },
    );

    test('closing answers the control check sent before it and ends the '
        'sync [SYN-060] [SYN-010]', () async {
      await killLoans(1);
      final answer = worker.control();
      final closing = Stopwatch()..start();
      await worker.close(grace: const Duration(seconds: 60));
      expect(closing.elapsed, lessThan(const Duration(seconds: 30)));
      expect((await soon(answer)).snapshot!.version, 1);
      expect((await soon(run)).outcome, SyncOutcome.failed);
    });

    test('closing answers the gateway call sent before it and ends the sync '
        '[SEC-030] [SYN-010]', () async {
      final answer = worker.call(_balance());
      final closing = Stopwatch()..start();
      await worker.close(grace: const Duration(seconds: 60));
      expect(closing.elapsed, lessThan(const Duration(seconds: 30)));
      expect((await soon(answer)).status, 200);
      expect((await soon(run)).outcome, SyncOutcome.failed);
    });
  });

  test('a gateway call made after a re-attestation was asked for carries the '
      'token that follows it [SEC-025] [SEC-030]', () async {
    final server = await FakePluxServer.start();
    server.gatewayEnabled = true;
    final root = Directory.systemTemp.createTempSync('plux_worker').path;
    final worker = await SyncWorker.start(_config(server, root));
    try {
      await worker.call(_balance());
      expect(server.tokensIssued, 1);
      server.requests.clear();
      final attesting = worker.reattest();
      await worker.call(_balance());
      await attesting;
      expect(server.reattestations, 1);
      expect(server.tokensIssued, 2);
      expect(server.requests.where((p) => p == _callPath), hasLength(1));
      expect(
        server.requests.indexOf(_callPath),
        greaterThan(
          server.requests.indexOf('/plux.v1.DeviceService/ReattestDevice'),
        ),
      );
    } finally {
      await worker.close();
      await server.close();
      Directory(root).deleteSync(recursive: true);
    }
  });

  test('closing answers a gateway call that waits for a re-attestation '
      '[SEC-025] [SEC-030]', () async {
    final server = await FakePluxServer.start();
    server.gatewayEnabled = true;
    final root = Directory.systemTemp.createTempSync('plux_worker').path;
    final worker = await SyncWorker.start(_config(server, root));
    try {
      await worker.call(_balance());
      final attesting = worker.reattest();
      final answer = worker.call(_balance());
      await worker.close(grace: const Duration(seconds: 30));
      await attesting;
      expect((await answer.timeout(const Duration(seconds: 5))).status, 200);
      expect(server.reattestations, 1);
    } finally {
      await server.close();
      Directory(root).deleteSync(recursive: true);
    }
  });

  test('carries gateway calls and challenges on the sync isolate, with typed failures across the boundary [SEC-030] [SEC-027]', () async {
    final server = await FakePluxServer.start();
    final root = Directory.systemTemp.createTempSync('plux_worker').path;
    final worker = await SyncWorker.start(
      SyncWorkerConfig(
        storeRoot: root,
        endpoint: server.endpoint,
        httpClient: http.Client.new,
        credentials: MemoryCredentialStore.new,
        deviceKeys: FakeDeviceKeys.new,
        attestation: FakeAttestation.new,
        sync: SyncConfig(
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
          supportsFeature: _all,
          verifierLimits: const VerifierLimits(
            maxDepth: 64,
            maxVisits: 1000000,
          ),
        ),
        baseline: (_) async => null,
      ),
    );
    try {
      // The fake server has no gateway: the refusal comes back typed, not
      // as an untyped isolate error.
      await expectLater(
        worker.call(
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
        ),
        throwsA(isA<DataFailure>()),
      );
      await expectLater(
        worker.challenge(
          dataSource: 'bank',
          operation: 'transfer',
          summaryJcs: Uint8List.fromList([123, 125]),
        ),
        throwsA(
          isA<PluxException>().having((e) => e.message, 'message', isNotEmpty),
        ),
      );
    } finally {
      await worker.close();
      await server.close();
      Directory(root).deleteSync(recursive: true);
    }
  });
}
