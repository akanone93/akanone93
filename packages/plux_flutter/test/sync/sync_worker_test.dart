// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'dart:io';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:plux_flutter/src/data/failure.dart';
import 'package:plux_flutter/src/data/gateway.dart';
import 'package:plux_flutter/src/errors/plux_exception.dart';
import 'package:plux_flutter/src/sync/api_client.dart';
import 'package:plux_flutter/src/sync/sync_engine.dart';
import 'package:plux_flutter/src/sync/sync_event.dart';
import 'package:plux_flutter/src/sync/sync_worker.dart';
import 'package:plux_flutter/src/verify/bundle_verifier.dart';

import '../store/store_test_support.dart';
import 'fake_device.dart';
import 'fake_server.dart';

bool _all(String _) => true;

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
      await expectLater(
        worker.activate(),
        throwsStateError,
        reason: 'nothing is staged',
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
