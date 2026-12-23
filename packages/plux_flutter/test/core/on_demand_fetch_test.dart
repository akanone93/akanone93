// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

// An asset delivered on demand (AST-005, ADR-0122): a sync leaves its file
// out, and the active release fetches it from Plux storage when a widget
// first shows it, checks it against the size and SHA-256 its signed bundle
// lists before anything reads it (SEC-052), and keeps it, so it is fetched
// once, within the disk quota (SYN-012, LIM-004).

import 'dart:io';
import 'dart:typed_data';

import 'package:crypto/crypto.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:plux_flutter/src/core/active_release.dart';
import 'package:plux_flutter/src/errors/plux_exception.dart';
import 'package:plux_flutter/src/security/content_key.dart';
import 'package:plux_flutter/src/store/release_record.dart';
import 'package:plux_flutter/src/store/release_store.dart';
import 'package:plux_flutter/src/sync/object_access.dart';
import 'package:plux_flutter/src/verify/bundle_verifier.dart';

import '../sync/fake_device.dart';
import '../sync/fake_server.dart';

Matcher _throwsCode(PluxErrorCode code) =>
    throwsA(isA<PluxException>().having((e) => e.code, 'code', code));

void main() {
  final demo = Goldens.load().bundles['loan-calculator/demo.pxb']!;
  // A short clip: any bytes do, the store names them by their SHA-256.
  final clip = Uint8List.fromList([for (var i = 0; i < 5000; i++) i % 251]);
  final clipHash = sha256.convert(clip).toString();
  final clipPath = '/v1/objects/assets/${clipHash.substring(0, 2)}/$clipHash';

  late FakePluxServer server;
  late String root;
  late ReleaseStore store;
  late ActiveRelease release;
  late http.Client client;

  setUp(() async {
    server = await FakePluxServer.start();
    server.serveObject('assets', clip);
    root = Directory.systemTemp.createTempSync('plux_on_demand').path;
    store = ReleaseStore.open(root);
    final app = Goldens.hashOf(demo);
    store
      ..writeObject(ObjectKind.bundles, app, demo)
      ..installBaseline(
        ReleaseRecord(
          sequence: 1,
          source: ReleaseSource.baseline,
          bundles: [RecordBundle(key: '', version: 1, hash: app)],
          onDemand: [clipHash],
        ),
      );
    release = ActiveRelease.open(
      store,
      store.record(1)!,
      const VerifierLimits(maxDepth: 64, maxVisits: 1 << 20),
    );
    client = http.Client();
  });
  tearDown(() async {
    client.close();
    release.retire();
    await server.close();
    Directory(root).deleteSync(recursive: true);
  });

  /// The device's credentials, as the runtime's sync isolate gives them.
  ObjectAccess device() =>
      fakeObjectAccess(client, server.endpoint, keys: FakeDeviceKeys());

  Future<String> fetch({
    int? size,
    int cap = 1 << 30,
    String? hash,
    ObjectAccess? device,
  }) => release.fetchOnDemand(
    hash ?? clipHash,
    size ?? clip.length,
    endpoint: server.endpoint,
    client: client,
    cap: cap,
    device: device,
  );

  int asked() => server.requests.where((p) => p == clipPath).length;

  List<FileSystemEntity> parts() =>
      Directory('$root/objects/tmp').listSync().toList();

  test('fetches an on-demand file from Plux storage, checks it and keeps '
      'it, so a second call is served from the store [AST-005]', () async {
    expect(release.onDemandPath(clipHash), isNull, reason: 'not synced');
    final path = await fetch();
    expect(path, store.objectPath(ObjectKind.assets, clipHash));
    expect(File(path).readAsBytesSync(), clip);
    expect(release.onDemandPath(clipHash), path);
    expect(asked(), 1);
    expect(await fetch(), path);
    expect(asked(), 1, reason: 'fetched once');
    expect(parts(), isEmpty);
  });

  test('callers asking at once share one download [AST-005]', () async {
    final paths = await Future.wait([fetch(), fetch(), fetch()]);
    expect(paths.toSet(), {store.objectPath(ObjectKind.assets, clipHash)});
    expect(asked(), 1);
  });

  test('a file that does not match its signed hash is refused with '
      'PLX-3045 and never kept; the next call fetches it again '
      '[AST-005] [SEC-052]', () async {
    server.faults[clipPath] = [const CorruptFault()];
    await expectLater(fetch(), _throwsCode(PluxErrorCode.assetHashMismatch));
    expect(store.hasObject(ObjectKind.assets, clipHash), isFalse);
    expect(parts(), isEmpty, reason: 'the part is deleted');
    expect(await fetch(), store.objectPath(ObjectKind.assets, clipHash));
    expect(asked(), 2);
  });

  test(
    'a file longer than its signed size is refused [AST-005] [SEC-052]',
    () async {
      await expectLater(
        fetch(size: clip.length - 1),
        _throwsCode(PluxErrorCode.assetHashMismatch),
      );
      expect(store.hasObject(ObjectKind.assets, clipHash), isFalse);
      expect(parts(), isEmpty);
    },
  );

  test('a file that would take the kept releases past the disk quota is '
      'refused before it is fetched [AST-005] [SYN-012] [LIM-004]', () async {
    final used = store.keptUsage();
    await expectLater(
      fetch(cap: used + clip.length - 1),
      _throwsCode(PluxErrorCode.diskQuotaExceeded),
    );
    expect(asked(), 0);
    expect(await fetch(cap: used + clip.length), isNotEmpty);
    expect(store.keptUsage(), used + clip.length, reason: 'counted once kept');
  });

  test(
    'a file the server does not have is reported as PLX-4002 [AST-005]',
    () async {
      final missing = sha256.convert([1, 2, 3]).toString();
      await expectLater(
        fetch(hash: missing, size: 3),
        _throwsCode(PluxErrorCode.propValueInvalid),
      );
      expect(store.hasObject(ObjectKind.assets, missing), isFalse);
    },
  );

  test('a file that is public is fetched without credentials, one that is not '
      'once more as this device [AST-005] [DEP-041] [SEC-021]', () async {
    await fetch(device: device());
    expect(server.objectRequests.map((r) => r.asDevice), [false]);
    expect(server.registrations, 0, reason: 'no token was needed');

    final path = store.objectPath(ObjectKind.assets, clipHash);
    File(path).deleteSync();
    server
      ..objectRequests.clear()
      ..privateObjects.add(clipPath);
    expect(await fetch(device: device()), path);
    expect(server.objectRequests.map((r) => r.asDevice), [false, true]);
    expect(File(path).readAsBytesSync(), clip);
  });

  test(
    'without a device only public files are fetched [AST-005] [SEC-142]',
    () async {
      server.privateObjects.add(clipPath);
      await expectLater(fetch(), _throwsCode(PluxErrorCode.propValueInvalid));
      expect(server.objectRequests.map((r) => r.asDevice), [false]);
      expect(server.registrations, 0);
    },
  );

  test("a confidential release's file is asked for as this device from the "
      'first request on [AST-005] [SEC-053]', () async {
    store.installBaseline(
      ReleaseRecord(
        sequence: 2,
        source: ReleaseSource.baseline,
        bundles: [
          RecordBundle(
            key: '',
            version: 2,
            hash: Goldens.hashOf(demo),
            features: const [confidentialFeature],
          ),
        ],
        onDemand: [clipHash],
      ),
    );
    release.retire();
    release = ActiveRelease.open(
      store,
      store.record(2)!,
      const VerifierLimits(maxDepth: 64, maxVisits: 1 << 20),
      decrypted: {'': demo},
    );
    server.privateObjects.add(clipPath);
    await fetch(device: device());
    expect(server.objectRequests.map((r) => r.asDevice), [true]);
  });

  test('a file served to the device is checked against its signed hash too '
      '[AST-005] [SEC-052]', () async {
    server
      ..privateObjects.add(clipPath)
      ..faults[clipPath] = [const StatusFault(404), const CorruptFault()];
    await expectLater(
      fetch(device: device()),
      _throwsCode(PluxErrorCode.assetHashMismatch),
    );
    expect(store.hasObject(ObjectKind.assets, clipHash), isFalse);
    expect(parts(), isEmpty);
  });

  test('a spent allowance is waited for, and the fetch goes on '
      '[AST-005] [DEP-041]', () async {
    server
      ..privateObjects.add(clipPath)
      ..faults[clipPath] = [
        const StatusFault(404),
        const StatusFault(429, retryAfter: '1'),
      ];
    expect(await fetch(device: device()), isNotEmpty);
    expect(server.objectRequests, hasLength(3));
  });

  test('a wait for the allowance ends when the release is released '
      '[AST-005] [DEP-041]', () async {
    server
      ..privateObjects.add(clipPath)
      ..faults[clipPath] = [
        const StatusFault(404),
        const StatusFault(429, retryAfter: '300'),
      ];
    final fetching = expectLater(
      fetch(device: device()).timeout(const Duration(seconds: 20)),
      _throwsCode(PluxErrorCode.propValueInvalid),
    );
    while (server.objectRequests.length < 2) {
      await Future<void>.delayed(const Duration(milliseconds: 5));
    }
    release.retire();
    await fetching;
    expect(server.objectRequests, hasLength(2));
  });

  test('a file this device may not have is reported after one request with '
      'credentials [AST-005] [DEP-041]', () async {
    server
      ..privateObjects.add(clipPath)
      ..deniedObjects.add(clipPath);
    await expectLater(
      fetch(device: device()),
      throwsA(
        isA<PluxException>()
            .having((e) => e.code, 'code', PluxErrorCode.propValueInvalid)
            .having((e) => e.message, 'message', contains('404')),
      ),
    );
    expect(server.objectRequests, hasLength(2));
    expect(parts(), isEmpty);
  });

  test('a malformed hash is refused without a request [AST-005]', () async {
    await expectLater(
      fetch(hash: '../bundles/x'),
      _throwsCode(PluxErrorCode.bundleMalformed),
    );
    expect(server.requests, isEmpty);
  });
}
