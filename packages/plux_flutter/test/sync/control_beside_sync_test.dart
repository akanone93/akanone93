// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

// Verifies: SYN-060, REL-006, REL-060, SEC-050, SEC-051 (a control check and
// a sync that run side by side).

import 'dart:async';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:plux_flutter/src/control/control_snapshot.dart';
import 'package:plux_flutter/src/control/fbs/control_controlfbs_generated.dart'
    as fbs;
import 'package:plux_flutter/src/errors/plux_exception.dart';
import 'package:plux_flutter/src/store/control_store.dart';
import 'package:plux_flutter/src/store/metadata_state.dart';
import 'package:plux_flutter/src/store/release_store.dart';
import 'package:plux_flutter/src/sync/api_client.dart';
import 'package:plux_flutter/src/sync/downloader.dart';
import 'package:plux_flutter/src/sync/sync_engine.dart';
import 'package:plux_flutter/src/sync/sync_event.dart';
import 'package:plux_flutter/src/verify/bundle_verifier.dart';
import 'package:plux_flutter/src/verify/manifest.dart';
import 'package:plux_flutter/src/verify/update_metadata.dart';

import '../control/control_support.dart';
import 'fake_device.dart';
import 'fake_metadata.dart';
import 'fake_server.dart';

/// An answer the client has and keeps back.
final class _Held {
  /// Completes once the server has answered.
  final Completer<void> answered = Completer();
  final Completer<void> _released = Completer();

  void release() => _released.complete();
}

/// A client that keeps the next answer of chosen calls back.
final class _HoldingClient extends http.BaseClient {
  final http.Client _inner = http.Client();
  final Map<String, _Held> _next = {};

  _Held hold(String call) => _next[call] = _Held();

  @override
  Future<http.StreamedResponse> send(http.BaseRequest request) async {
    final held = _next.remove(request.url.pathSegments.last);
    final answer = await _inner.send(request);
    if (held != null) {
      held.answered.complete();
      await held._released.future;
    }
    return answer;
  }

  @override
  void close() => _inner.close();
}

void main() {
  final goldens = Goldens.load();
  final demo = goldens.bundles['loan-calculator/demo.pxb']!;
  final loans = goldens.bundles['loan-calculator/loans.pxb']!;
  final features = goldens.bundles['features/features.pxb']!;
  final tasks = goldens.bundles['features/tasks.pxb']!;

  late FakePluxServer server;
  late ControlFixture control;
  late String root;
  late _HoldingClient client;
  late Completer<void> waiting, allowed;

  setUp(() async {
    server = await FakePluxServer.start();
    control = await ControlFixture.create();
    root = Directory.systemTemp.createTempSync('plux_beside').path;
    client = _HoldingClient();
    waiting = Completer();
    allowed = Completer();
  });
  tearDown(() async {
    client.close();
    await server.close();
    Directory(root).deleteSync(recursive: true);
  });

  SyncEngine engine({List<TrustedKey>? keys}) => SyncEngine(
    config: SyncConfig(
      appId: FakePluxServer.app,
      environment: FakePluxServer.environment,
      channel: FakePluxServer.channel,
      keys: [
        ...keys ?? [server.trustedKey],
        control.trusted(),
      ],
      device: const DeviceInfo(
        platform: 'android',
        osVersion: '14',
        runtimeVersion: '0.1.0',
        hostBuild: '1',
      ),
      supportsFeature: (_) => true,
      verifierLimits: const VerifierLimits(maxDepth: 64, maxVisits: 1000000),
      production: false,
    ),
    store: ReleaseStore.open(root),
    api: PluxApiClient(client, server.endpoint),
    downloader: Downloader(
      client,
      sleep: (_) {
        if (!waiting.isCompleted) waiting.complete();
        return allowed.future;
      },
    ),
    credentials: MemoryCredentialStore(),
    keys: FakeDeviceKeys(),
    attestation: FakeAttestation(),
    clock: () => DateTime.utc(2026, 10, 8, 12),
  );

  /// Makes [sequence], with the bundles of the demo app, active.
  Future<void> install(SyncEngine e, int sequence) async {
    server.release = FakeRelease(sequence, demo, {'loans': loans});
    final r = await e.run((_) {});
    expect(r.outcome, SyncOutcome.staged, reason: '${r.error}');
    e.store.activate();
  }

  /// Serves release [sequence] with new bundles, whose first download is
  /// told to wait for the device's allowance.
  void serveWaiting(int sequence) {
    final path = server.serveObject(
      'bundles',
      features,
      name: Goldens.hashOf(features),
    );
    server
      ..release = FakeRelease(sequence, features, {'loans': tasks})
      ..faults[path] = [const StatusFault(429, retryAfter: '300')];
  }

  void expectEnded(SyncResult r, SyncEngine e, {required int active}) {
    expect(r.outcome, SyncOutcome.failed);
    expect(r.error!.code, PluxErrorCode.syncFailed);
    expect(r.error!.details['cause'], PluxErrorCode.forcedRollbackApplied.id);
    expect(e.store.pointer.staged, isNull, reason: 'nothing to activate');
    expect(e.store.pointer.active, active);
    expect(ReleaseStore.open(root).pointer.staged, isNull);
  }

  group('a sync that waits', () {
    test('does not stage its release after a rollback was ordered, and the '
        'next release is installed as usual [SYN-060] [REL-006]', () async {
      final e = engine();
      await install(e, 10);
      await install(e, 11);
      serveWaiting(12);
      final run = e.run((_) {});
      await waiting.future;

      await serveControl(
        server,
        control,
        1,
        rollback: rollbackTo(10, through: 12),
      );
      expect((await e.checkControl()).rolledBackTo, 10);
      expect(e.store.pointer.active, 10, reason: 'while the sync waits');
      allowed.complete();
      expectEnded(await run, e, active: 10);

      server.release = FakeRelease(13, features, {'loans': tasks});
      final next = await e.run((_) {});
      expect(next.outcome, SyncOutcome.staged, reason: '${next.error}');
      expect(e.store.pointer.staged, 13);
    });

    test('does not stage its release when the order names the release '
        'already active [SYN-060] [REL-006]', () async {
      final e = engine();
      await install(e, 10);
      serveWaiting(11);
      final run = e.run((_) {});
      await waiting.future;
      await serveControl(
        server,
        control,
        1,
        rollback: rollbackTo(10, through: 11),
      );
      final outcome = await e.checkControl();
      expect((outcome.rolledBackTo, outcome.error), (null, null));
      allowed.complete();
      expectEnded(await run, e, active: 10);
    });

    test('stages its release when the order cannot be followed: a device '
        'without that release has nothing to go back to [SYN-060]', () async {
      final e = engine();
      serveWaiting(11);
      final run = e.run((_) {});
      await waiting.future;
      await serveControl(
        server,
        control,
        1,
        rollback: rollbackTo(10, through: 11),
      );
      final outcome = await e.checkControl();
      expect(outcome.error!.code, PluxErrorCode.rollbackRejected);
      allowed.complete();
      final r = await run;
      expect(r.outcome, SyncOutcome.staged, reason: '${r.error}');
    });

    test('stages its release beside one that was activated meanwhile '
        '[SYN-004] [SYN-012]', () async {
      final e = engine();
      await install(e, 10);
      server.release = FakeRelease(11, demo, {'loans': loans});
      expect((await e.run((_) {})).outcome, SyncOutcome.staged);
      serveWaiting(12);
      final run = e.run((_) {});
      await waiting.future;
      e.store.activate();
      allowed.complete();
      final r = await run;
      expect(r.outcome, SyncOutcome.staged, reason: '${r.error}');
      final p = e.store.pointer;
      expect((p.active, p.lastKnownGood, p.staged), (11, 10, 12));
      for (final b in e.store.record(11)!.bundles) {
        expect(e.store.hasObject(ObjectKind.bundles, b.hash), isTrue);
      }
    });

    test('stages its release after the active one was reverted, and the '
        'reverted one stays refused [SYN-006]', () async {
      final e = engine();
      await install(e, 10);
      await install(e, 11);
      serveWaiting(12);
      final run = e.run((_) {});
      await waiting.future;
      expect(e.store.revert(), isTrue);
      allowed.complete();
      final r = await run;
      expect(r.outcome, SyncOutcome.staged, reason: '${r.error}');
      final p = e.store.pointer;
      expect((p.active, p.rejected, p.staged), (10, 11, 12));
    });

    test('stages its release after a feature was switched off: the switch '
        'holds in every release [REL-060]', () async {
      final e = engine();
      await install(e, 10);
      serveWaiting(11);
      final run = e.run((_) {});
      await waiting.future;
      await serveControl(
        server,
        control,
        1,
        switches: [killSwitch(fbs.SwitchScope.Plugin, 'loans')],
      );
      final outcome = await e.checkControl();
      bool off(ControlSnapshot s) =>
          s.isOff(SwitchKind.plugin, 'loans', () => const {});
      expect(off(outcome.snapshot!), isTrue);
      allowed.complete();
      expect((await run).outcome, SyncOutcome.staged);
      expect(off(ControlDocumentStore(root).read()!.snapshot), isTrue);
    });
  });

  test('a rollback ordered while the manifest is asked for ends the sync '
      'before it downloads [SYN-060] [REL-006]', () async {
    final e = engine();
    await install(e, 10);
    await install(e, 11);
    server.release = FakeRelease(12, features, {'loans': tasks});
    server.objectRequests.clear();
    final manifest = client.hold('GetManifest');
    final run = e.run((_) {});
    await manifest.answered.future;
    await serveControl(
      server,
      control,
      1,
      rollback: rollbackTo(10, through: 12),
    );
    expect((await e.checkControl()).rolledBackTo, 10);
    manifest.release();
    expectEnded(await run, e, active: 10);
    expect(server.objectRequests, isEmpty);
  });

  test('a withdrawn release the device never had is not installed after the '
      'order, a newer one is, and so is that release once the order is '
      'withdrawn [SYN-060] [REL-006] [REL-060]', () async {
    final e = engine();
    await install(e, 10);
    await serveControl(
      server,
      control,
      1,
      rollback: rollbackTo(10, through: 12),
    );
    expect((await e.checkControl()).error, isNull);
    server
      ..release = FakeRelease(12, features, {'loans': tasks})
      ..objectRequests.clear();
    for (var i = 0; i < 2; i++) {
      final held = await e.run((_) {});
      expect(held.outcome, SyncOutcome.upToDate, reason: '${held.error}');
      expect((held.sequence, e.store.pointer.staged), (10, null));
    }
    expect(server.objectRequests, isEmpty);

    await serveControl(server, control, 2);
    await e.checkControl();
    final back = await e.run((_) {});
    expect(back.outcome, SyncOutcome.staged, reason: '${back.error}');
    expect(e.store.pointer.staged, 12);

    await serveControl(
      server,
      control,
      3,
      rollback: rollbackTo(10, through: 12),
    );
    await e.checkControl();
    expect(e.store.pointer.staged, isNull);
    server.release = FakeRelease(13, features, {'loans': tasks});
    final fix = await e.run((_) {});
    expect(fix.outcome, SyncOutcome.staged, reason: '${fix.error}');
    expect(e.store.pointer.staged, 13);
  });

  group('a background sync, which has its own copy of the store,', () {
    test('neither undoes a rollback ordered while it runs nor stages the '
        'withdrawn release [SYN-014] [SYN-060] [REL-006]', () async {
      final foreground = engine();
      await install(foreground, 10);
      await install(foreground, 11);
      serveWaiting(12);
      final background = engine();
      final run = background.run((_) {});
      await waiting.future;
      await serveControl(
        server,
        control,
        1,
        rollback: rollbackTo(10, through: 12),
      );
      expect((await foreground.checkControl()).rolledBackTo, 10);
      allowed.complete();
      expect((await run).outcome, SyncOutcome.failed);
      final p = ReleaseStore.open(root).pointer;
      expect((p.active, p.staged), (10, null));
    });

    test('that asked for the manifest before the rollback keeps it too '
        '[SYN-014] [SYN-060] [REL-006]', () async {
      final foreground = engine();
      await install(foreground, 10);
      await install(foreground, 11);
      server.release = FakeRelease(13, features, {'loans': tasks});
      final manifest = client.hold('GetManifest');
      final run = engine().run((_) {});
      await manifest.answered.future;
      await serveControl(
        server,
        control,
        1,
        rollback: rollbackTo(10, through: 12),
      );
      expect((await foreground.checkControl()).rolledBackTo, 10);
      manifest.release();
      expect((await run).outcome, SyncOutcome.staged);
      final p = ReleaseStore.open(root).pointer;
      expect((p.active, p.staged), (10, 13), reason: 'the fix, beside 10');
    });
  });

  group('the metadata chain', () {
    late FakeMetadata metadata;
    setUp(() async {
      server.metadata = metadata = await FakeMetadata.create(
        await MetaKey.of(9),
      );
      server.release = FakeRelease(10, demo, {'loans': loans});
    });
    MetadataState state() => MetadataStore(root).read();

    test('keeps the control version a check accepted while a sync learned '
        'the keys [SEC-050] [SYN-060]', () async {
      final e = engine(keys: metadata.embedded);
      await serveControl(server, control, 3);
      final keys = client.hold('GetRootKeys');
      final run = e.run((_) {});
      await keys.answered.future;
      expect((await e.checkControl()).snapshot!.version, 3);
      keys.release();
      final r = await run;
      expect(r.outcome, SyncOutcome.staged, reason: '${r.error}');
      expect(state().floor.control, 3);
      expect(state().floor.timestamp, 9);

      await serveControl(server, control, 2);
      expect(
        (await e.checkControl()).error!.code,
        PluxErrorCode.controlRollbackRejected,
      );
    });

    test('keeps the versions a sync accepted while a check learned the keys '
        '[SEC-050] [SYN-060]', () async {
      final e = engine(keys: metadata.embedded);
      await serveControl(server, control, 3);
      final keys = client.hold('GetRootKeys');
      final check = e.checkControl();
      await keys.answered.future;
      final r = await e.run((_) {});
      expect(r.outcome, SyncOutcome.staged, reason: '${r.error}');
      keys.release();
      expect((await check).snapshot!.version, 3);
      final floor = state().floor;
      expect((floor.timestamp, floor.snapshot, floor.targets), (9, 3, 5));
      expect(floor.control, 3);
    });

    test('keeps the root a sync followed to while a check held an older '
        'answer, and the check verifies under it [SEC-051]', () async {
      final e = engine(keys: metadata.embedded);
      await serveControl(server, control, 3);
      final keys = client.hold('GetRootKeys');
      final check = e.checkControl();
      await keys.answered.future;
      await metadata.rotate();
      final r = await e.run((_) {});
      expect(r.outcome, SyncOutcome.staged, reason: '${r.error}');
      keys.release();
      final outcome = await check;
      expect((await loadRoot(state().root!)).version, 2);
      // The new root delegates no control role.
      expect(outcome.error!.code, PluxErrorCode.controlSignatureInvalid);
      expect(state().floor.timestamp, 9);
    });

    /// Installs release 10, holds a sync of release 11 and lets a control
    /// check follow the chain to the root [rotate] publishes.
    Future<(SyncEngine, Future<SyncResult>)> rotatedMeanwhile(
      Future<void> Function() rotate,
    ) async {
      final e = engine(keys: metadata.embedded);
      await install(e, 10);
      serveWaiting(11);
      server.requests.clear();
      final run = e.run((_) {});
      await waiting.future;
      await rotate();
      // A signature the root in force does not know makes it look for a
      // newer one.
      final stranger = await ControlFixture.create();
      await serveControl(server, control, 3, signer: stranger);
      final outcome = await e.checkControl();
      expect(outcome.error!.code, PluxErrorCode.controlSignatureInvalid);
      expect((await loadRoot(state().root!)).version, 2);
      return (e, run);
    }

    test('is verified again before a release is staged under a root that '
        'changed meanwhile [SEC-051] [SEC-052]', () async {
      final (e, run) = await rotatedMeanwhile(metadata.rotate);
      allowed.complete();
      final r = await run;
      expect(r.outcome, SyncOutcome.staged, reason: '${r.error}');
      expect(e.store.pointer.staged, 11);
      expect(
        server.requests.where((p) => p.endsWith('/timestamp.json')),
        hasLength(2),
        reason: 'once under each root',
      );
    });

    test('that does not hold under the new root stages nothing [SEC-051] '
        '[SEC-052]', () async {
      final (e, run) = await rotatedMeanwhile(() async {
        final retired = metadata.files['timestamp.json']!;
        await metadata.rotate();
        metadata.files['timestamp.json'] = retired;
      });
      allowed.complete();
      final r = await run;
      expect(r.outcome, SyncOutcome.failed);
      expect(r.error!.code, PluxErrorCode.updateMetadataInvalid);
      expect(e.store.pointer.staged, isNull);
      expect(e.store.pointer.active, 10);
    });
  });

  test('two control checks run one after the other, so an older answer '
      'never meets a newer document [SYN-060]', () async {
    final e = engine();
    await serveControl(server, control, 2);
    final answer = client.hold('GetSignedControl');
    final first = e.checkControl();
    await answer.answered.future;
    await serveControl(server, control, 3);
    final second = e.checkControl();
    await Future.any([
      second,
      Future<void>.delayed(const Duration(milliseconds: 300)),
    ]);
    answer.release();
    expect((await first).error, isNull);
    expect((await second).snapshot!.version, 3);
    expect(ControlDocumentStore(root).read()!.snapshot.version, 3);
    expect(MetadataStore(root).read().floor.control, 3);
  });
}
