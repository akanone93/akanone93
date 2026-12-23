// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

// Verifies: QA-008, SEC-052, SYN-060, REL-060, REL-006 (attacks on the forced
// rollback of the signed control document).

import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:plux_flutter/src/errors/plux_exception.dart';
import 'package:plux_flutter/src/store/control_store.dart';
import 'package:plux_flutter/src/store/release_store.dart';
import 'package:plux_flutter/src/sync/api_client.dart';
import 'package:plux_flutter/src/sync/downloader.dart';
import 'package:plux_flutter/src/sync/sync_engine.dart';
import 'package:plux_flutter/src/sync/sync_event.dart';
import 'package:plux_flutter/src/verify/bundle_verifier.dart';

import '../control/control_support.dart';
import 'fake_device.dart';
import 'fake_server.dart';

const _controlCall = '/plux.v1.ManifestService/GetSignedControl';

void main() {
  final goldens = Goldens.load();
  final demo = goldens.bundles['loan-calculator/demo.pxb']!;
  final loans = goldens.bundles['loan-calculator/loans.pxb']!;
  final features = goldens.bundles['features/features.pxb']!;
  final tasks = goldens.bundles['features/tasks.pxb']!;
  final start = DateTime.utc(2026, 10, 8, 12);

  late FakePluxServer server;
  late ControlFixture control;
  late String root;
  late http.Client client;
  late DateTime now;

  setUp(() async {
    server = await FakePluxServer.start();
    control = await ControlFixture.create();
    root = Directory.systemTemp.createTempSync('plux_attack').path;
    client = http.Client();
    now = start;
  });
  tearDown(() async {
    client.close();
    await server.close();
    Directory(root).deleteSync(recursive: true);
  });

  SyncEngine engine() => SyncEngine(
    config: SyncConfig(
      appId: FakePluxServer.app,
      environment: FakePluxServer.environment,
      channel: FakePluxServer.channel,
      keys: [server.trustedKey, control.trusted()],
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
    downloader: Downloader(client, sleep: (_) async {}),
    credentials: MemoryCredentialStore(),
    keys: FakeDeviceKeys(),
    attestation: FakeAttestation(),
    clock: () => now,
  );

  /// A device on release 10 that has followed the order, of document 2,
  /// withdrawing releases 11 to 12.
  Future<SyncEngine> ordered() async {
    final e = engine();
    server.release = FakeRelease(10, demo, {'loans': loans});
    final r = await e.run((_) {});
    expect(r.outcome, SyncOutcome.staged, reason: '${r.error}');
    e.store.activate();
    await serveControl(
      server,
      control,
      2,
      rollback: rollbackTo(10, through: 12),
    );
    expect((await e.checkControl()).error, isNull);
    return e;
  }

  void serve(int sequence) {
    server.release = FakeRelease(sequence, features, {'loans': tasks});
  }

  Future<void> expectHeldBack(SyncEngine e) async {
    serve(12);
    server.objectRequests.clear();
    final r = await e.run((_) {});
    expect(r.outcome, SyncOutcome.upToDate, reason: '${r.error}');
    expect((e.store.pointer.active, e.store.pointer.staged), (10, null));
    expect(server.objectRequests, isEmpty);
  }

  void expectOrderInForce() {
    final held = ControlDocumentStore(root).read()!.snapshot;
    expect((held.version, held.rollback!.withdrawnThrough), (2, 12));
  }

  test('a document whose withdrawnThrough was changed after signing is '
      'refused (PLX-3100) [SEC-052] [QA-008]', () async {
    final e = await ordered();
    final forged = control.document(
      version: 3,
      app: FakePluxServer.app,
      channel: FakePluxServer.channel,
      expires: DateTime.utc(2100),
      rollback: rollbackTo(10, through: 11),
    );
    await serveControl(
      server,
      control,
      3,
      rollback: rollbackTo(10, through: 12),
      afterSigning: (signed) => signed['document'] = base64.encode(forged),
    );
    expect(
      (await e.checkControl()).error!.code,
      PluxErrorCode.controlSignatureInvalid,
    );
    expectOrderInForce();
    await expectHeldBack(e);
  });

  test('a replayed older document without the order is refused (PLX-3102) '
      '[SYN-060] [REL-006] [QA-008]', () async {
    final e = await ordered();
    await serveControl(server, control, 1);
    expect(
      (await e.checkControl()).error!.code,
      PluxErrorCode.controlRollbackRejected,
    );
    expectOrderInForce();
    await expectHeldBack(e);
  });

  test('a document signed by another key without the order is refused '
      '[SEC-052] [QA-008]', () async {
    final e = await ordered();
    final stranger = await ControlFixture.create();
    await serveControl(server, control, 3, signer: stranger);
    expect(
      (await e.checkControl()).error!.code,
      PluxErrorCode.controlSignatureInvalid,
    );
    expectOrderInForce();
    await expectHeldBack(e);
  });

  test('an expired order still holds 12 back when the control call fails for '
      'days, and 13 is installed [REL-060] [SYN-060]', () async {
    final e = await ordered();
    final expires = start.add(const Duration(hours: 24));
    server
      ..controlEtag = '"c3"'
      ..controlFile = await control.file(
        control.document(
          version: 3,
          app: FakePluxServer.app,
          channel: FakePluxServer.channel,
          issued: start,
          expires: expires,
          rollback: rollbackTo(10, through: 12),
        ),
        version: 3,
        app: FakePluxServer.app,
        channel: FakePluxServer.channel,
        issued: start,
        expires: expires,
      );
    expect((await e.checkControl()).error, isNull);
    now = start.add(const Duration(days: 5));
    server.faults[_controlCall] = [const StatusFault(503)];
    expect((await e.checkControl()).expired, isTrue);
    server.controlFile = null;
    expect((await e.checkControl()).expired, isTrue);
    await expectHeldBack(e);
    serve(13);
    final r = await e.run((_) {});
    expect(r.outcome, SyncOutcome.staged, reason: '${r.error}');
    expect(e.store.pointer.staged, 13);
  });

  test('a manifest for 12 served again and again never stages it nor '
      'downloads its bundles [REL-006]', () async {
    final e = await ordered();
    for (var i = 0; i < 5; i++) {
      await expectHeldBack(e);
    }
  });

  test('after a restart 12 is still held back without asking for the control '
      'document [SYN-060]', () async {
    await ordered();
    server.requests.clear();
    await expectHeldBack(engine());
    expect(server.requests, isNot(contains(_controlCall)));
  });

  test('with an unreadable stored control document nothing newer is staged '
      'until a check has replaced it [REL-060] [QA-008]', () async {
    await ordered();
    File('$root/control-document').writeAsStringSync('{"etag":');
    final e = engine();
    for (final sequence in [12, 13]) {
      serve(sequence);
      final r = await e.run((_) {});
      expect(r.outcome, SyncOutcome.upToDate, reason: '${r.error}');
      expect(e.store.pointer.staged, isNull);
    }

    // The same document, asked for again, puts the order back.
    final check = await e.checkControl();
    expect(check.error, isNull);
    final fix = await e.run((_) {});
    expect(fix.outcome, SyncOutcome.staged, reason: '${fix.error}');
    expect(e.store.pointer.staged, 13);
  });

  test('a withdrawn release that is staged, because the app stopped before it '
      'followed the order, is dropped instead of activated [REL-060] '
      '[QA-009]', () async {
    await ordered();
    final before = engine();
    before.store.writePointer(before.store.pointer.copyWith(staged: 12));

    final e = engine()..activate();
    expect((e.store.pointer.active, e.store.pointer.staged), (10, null));
    e.activate();
    expect(e.store.pointer.active, 10, reason: 'nothing is staged');
  });
}
