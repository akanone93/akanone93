// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'dart:convert';
import 'dart:io';

import 'package:crypto/crypto.dart' show sha256;
import 'package:cryptography/cryptography.dart' show SimpleKeyPair;
import 'package:cryptography/dart.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:plux_flutter/src/assets/assets.dart';
import 'package:plux_flutter/src/bundle/container.dart';
import 'package:plux_flutter/src/bundle/fbs/bundle_fbs_generated.dart' as fbs;
import 'package:plux_flutter/src/core/active_release.dart';
import 'package:plux_flutter/src/devtools_api/dev_kept.dart';
import 'package:plux_flutter/src/devtools_api/dev_overlay.dart';
import 'package:plux_flutter/src/devtools_api/dev_session.dart';
import 'package:plux_flutter/src/errors/plux_exception.dart';
import 'package:plux_flutter/src/render/values.dart' show uuidString;
import 'package:plux_flutter/src/store/kv_store.dart';
import 'package:plux_flutter/src/store/release_record.dart';
import 'package:plux_flutter/src/store/release_store.dart';
import 'package:plux_flutter/src/verify/bundle_verifier.dart';
import 'package:plux_flutter/src/verify/jcs.dart';
import 'package:plux_flutter/src/verify/manifest.dart';

import '../sync/fake_device.dart';
import '../sync/fake_server.dart';

const _limits = VerifierLimits(maxDepth: 64, maxVisits: 1000000);
const _bundles = '../../schema/testdata/bundles';

final _ed = DartEd25519(sha512: const DartSha512());

Uint8List _read(String name) => File('$_bundles/$name').readAsBytesSync();

String _hash(Uint8List data) => hexEncode(Uint8List.sublistView(data, 16, 48));

String _pageId(Section s) {
  final b = ByteData.sublistView(s.id);
  return uuidString((b.getUint64(0), b.getUint64(8)));
}

/// The loans plugin with its first page replaced by a page of another
/// bundle: the same page ID, other bytes.
(Uint8List, String) _changedLoans() {
  final loans = BundleContainer.parse(_read('loan-calculator/loans.pxb'));
  final other = BundleContainer.parse(_read('state/notes.pxb'));
  final page = loans.ofKind(SectionKind.page).first;
  final donor = other.ofKind(SectionKind.page).first;
  final data = encodeBundle(loans.kind, [
    for (final s in loans.sections)
      identical(s, page) ? Section(s.kind, s.id, s.hash, donor.data) : s,
  ]);
  return (data, _pageId(page));
}

Future<(TrustedKey, SimpleKeyPair)> _key(String id) async {
  final pair = await _ed.newKeyPair();
  final pub = await pair.extractPublicKey();
  return (
    TrustedKey(
      keyId: id,
      algorithm: 'ed25519',
      role: 'targets',
      publicKey: Uint8List.fromList(pub.bytes),
    ),
    pair,
  );
}

Map<String, Object?> _ref(Uint8List data, Map<String, Object?> more) => {
  'hash': 'sha256:${_hash(data)}',
  'size': data.length,
  'requiredFeatures': <String>[],
  'minRuntime': '0.0.0',
  ...more,
};

/// A dev bundle: a manifest signed by [signer] (named [keyId]) and the
/// bundles in [supply].
Future<DevBundle> _bundle({
  required SimpleKeyPair signer,
  required String keyId,
  required int sequence,
  required Uint8List app,
  required Uint8List plugin,
  Set<Uint8List> supply = const {},
  bool session = true,
  Map<String, List<String>> incompatible = const {},
  String expires = '2099-01-01T00:00:00Z',
}) async {
  final signed = Uint8List.fromList(
    utf8.encode(
      canonicalJson({
        'type': 'manifest',
        'specVersion': 1,
        'role': 'targets',
        'app': 'demo',
        'environment': 'dev',
        'channel': 'main',
        'releaseSequence': sequence,
        'issuedAt': '2026-10-23T10:00:00Z',
        'expires': expires,
        'appBundle': _ref(app, {}),
        'plugins': [
          _ref(plugin, {'key': 'loans', 'version': 2}),
        ],
        'control': {'killSwitches': <String>[]},
        if (session)
          'developmentSession': {'sessionId': 's1', 'sequenceSpace': 1},
      }),
    ),
  );
  final sig = await _ed.sign(signed, keyPair: signer);
  final envelope = utf8.encode(
    jsonEncode({
      'signed': base64.encode(signed),
      'signatures': [
        {'keyid': keyId, 'alg': 'ed25519', 'sig': base64.encode(sig.bytes)},
      ],
    }),
  );
  return DevBundle(
    sequence: sequence,
    manifest: Uint8List.fromList(envelope),
    sections: {for (final d in supply) 'sha256:${_hash(d)}': d},
    incompatibleScopes: incompatible,
  );
}

Map<String, String> _files(String root) => {
  for (final f in Directory(root).listSync(recursive: true).whereType<File>())
    if (!f.path.startsWith('$root/dev-session'))
      f.path.substring(root.length): base64.encode(f.readAsBytesSync()),
};

Matcher _code(PluxErrorCode c) =>
    isA<PluxException>().having((e) => e.code, 'code', c);

/// The platform's secret store, in memory.
final class _Secrets implements SecretStore {
  final Map<String, String> values = {};

  @override
  Future<String?> read(String name) async => values[name];

  @override
  Future<void> write(String name, String value) async => values[name] = value;

  @override
  Future<void> delete(String name) async => values.remove(name);
}

/// Whether [needle] occurs in [hay].
bool _holds(Uint8List hay, Uint8List needle) {
  outer:
  for (var i = 0; i + needle.length <= hay.length; i++) {
    for (var j = 0; j < needle.length; j++) {
      if (hay[i + j] != needle[j]) continue outer;
    }
    return true;
  }
  return false;
}

/// The bytes of every file under [path], by path.
int _bytesUnder(String path) => Directory(path).existsSync()
    ? Directory(path)
          .listSync(recursive: true)
          .whereType<File>()
          .fold(0, (n, f) => n + f.lengthSync())
    : 0;

void main() {
  late Directory base;
  late Directory dir;
  late ValueNotifier<ActiveRelease?> active;
  late List<(String, List<String>)> resets;
  late TrustedKey devKey;
  late SimpleKeyPair devPair;
  late Uint8List app;
  late Uint8List loans;
  late FakePluxServer server;
  late http.Client client;
  late FakeDeviceKeys deviceKeys;

  ActiveRelease openProduction() {
    final store = ReleaseStore.open(dir.path);
    return ActiveRelease.open(
      store,
      store.record(store.pointer.active!)!,
      _limits,
    );
  }

  DevOverlayApplier applier({
    List<TrustedKey>? keys,
    ValueNotifier<ActiveRelease?>? on,
    DevKeep? keep,
    DateTime Function()? clock,
    int? diskQuota,
  }) => DevOverlayApplier(
    storeRoot: dir.path,
    active: on ?? active,
    keep: keep,
    clock: clock,
    diskQuota: diskQuota,
    app: 'demo',
    environment: 'dev',
    channel: 'main',
    devRootKeys: keys ?? [devKey],
    limits: _limits,
    httpClient: http.Client.new,
    objects: fakeObjectAccess(client, server.endpoint, keys: deviceKeys),
    supportsFeature: (_) => true,
    runtimeVersion: '99.0.0',
    reloadProduction: () async {
      final previous = active.value;
      active.value = openProduction();
      previous?.retire();
    },
    resetScopes: (page, scopes) async => resets.add((page, scopes)),
  );

  setUp(() async {
    server = await FakePluxServer.start();
    client = http.Client();
    deviceKeys = FakeDeviceKeys();
    base = Directory.systemTemp.createTempSync('plux_dev_overlay');
    // The runtime's layout: <storage>/<app>/<environment>/<channel>.
    dir = Directory('${base.path}/demo/dev/main')..createSync(recursive: true);
    resets = [];
    (devKey, devPair) = await _key('dev-1');
    app = _read('loan-calculator/demo.pxb');
    loans = _read('loan-calculator/loans.pxb');
    final store = ReleaseStore.open(dir.path);
    final bundles = <RecordBundle>[];
    for (final (key, data) in [('', app), ('loans', loans)]) {
      store.writeObject(ObjectKind.bundles, _hash(data), data);
      bundles.add(
        RecordBundle(
          key: key,
          version: 1,
          hash: _hash(data),
          features:
              fbs.Meta(
                BundleContainer.parse(data)
                    .ofKind(SectionKind.meta)
                    .single
                    .data,
              ).requiredFeatures ??
              const [],
        ),
      );
    }
    store.installBaseline(
      ReleaseRecord(
        sequence: 5,
        source: ReleaseSource.baseline,
        bundles: bundles,
      ),
    );
    active = ValueNotifier(openProduction());
  });

  tearDown(() async {
    client.close();
    await server.close();
    if (base.existsSync()) base.deleteSync(recursive: true);
  });

  /// The asset files [bundles] index that a plain device uses, by SHA-256.
  Set<String> filesOf(List<Uint8List> bundles) => {
    for (final b in bundles)
      for (final a in assetsOf(BundleContainer.parse(b))) ...[
        ?preferredFiles(a, AssetDevice.plain).firstOrNull,
        for (final f in a.localeFiles ?? const <fbs.AssetLocaleFile>[])
          hexEncode(f.hash ?? const []),
      ],
  };

  String objectPath(String h) => '/v1/objects/assets/${h.substring(0, 2)}/$h';

  test('a dev bundle brings the asset files its bundles index, downloaded by hash and verified, with no release [DEV-010] [AST-001] [SEC-052]', () async {
    final (changed, _) = _changedLoans();
    final files = filesOf([app, changed]);
    expect(files, isNotEmpty, reason: 'the fixture indexes assets');
    final overlay = applier();
    final result = await overlay.apply(
      await _bundle(
        signer: devPair,
        keyId: 'dev-1',
        sequence: 7,
        app: app,
        plugin: changed,
        supply: {changed},
      ),
    );
    expect(result.error, isNull);
    for (final h in files) {
      final path = active.value!.assetPath(h);
      expect(path, isNotNull, reason: 'asset file $h is in the overlay');
      expect(sha256.convert(File(path!).readAsBytesSync()).toString(), h);
      expect(server.requests, contains(objectPath(h)));
    }
    expect(active.value!.record.assets.toSet(), files);

    // The next frame names the same files: none is downloaded again.
    final before = server.requests.length;
    final again = await overlay.apply(
      await _bundle(
        signer: devPair,
        keyId: 'dev-1',
        sequence: 8,
        app: app,
        plugin: changed,
      ),
    );
    expect(again.error, isNull);
    expect(
      server.requests.skip(before).where((p) => p.startsWith('/v1/objects/')),
      isEmpty,
    );
  });

  group('the files of a draft are served to the paired device only', () {
    late Uint8List changed;
    late Set<String> files;
    setUp(() {
      (changed, _) = _changedLoans();
      files = filesOf([app, changed]);
      server.privateObjects.addAll(files.map(objectPath));
    });

    Future<DevBundle> frame() => _bundle(
      signer: devPair,
      keyId: 'dev-1',
      sequence: 7,
      app: app,
      plugin: changed,
      supply: {changed},
    );

    test(
      'every request carries the credentials of the paired device, made on '
      'the isolate that holds its key [DEV-010] [DEP-041] [SEC-021]',
      () async {
        server.objectNonce = 'n-1';
        final result = await applier().apply(await frame());
        expect(result.error, isNull);
        for (final h in files) {
          expect(active.value!.assetPath(h), isNotNull);
        }
        final asked = server.objectRequests;
        expect(asked.map((r) => r.path).toSet(), files.map(objectPath).toSet());
        expect(asked.where((r) => !r.asDevice), isEmpty);
        expect({
          for (final r in asked) r.claims['jti'],
        }, hasLength(asked.length));
        // A key copied to the background isolate would leave these uncounted:
        // one signature per request, and one for the token exchange.
        expect(
          deviceKeys.signed,
          hasLength(asked.length + server.tokensIssued),
        );
        expect(server.tokensIssued, 1);
      },
    );

    test('a spent allowance is waited for, a refused token replaced, and the '
        'frame applied [DEV-010] [DEP-041]', () async {
      final victim = objectPath(files.first);
      server
        ..faults[victim] = [const StatusFault(429, retryAfter: '1')]
        ..tokenEndsAt = victim;
      final result = await applier().apply(await frame());
      expect(result.error, isNull);
      expect(
        server.objectRequests.where((r) => r.path == victim),
        hasLength(3),
      );
      expect(server.tokensIssued, 2);
    });

    test('ending the session gives up a frame that waits for the allowance '
        '[DEV-010] [DEP-041]', () async {
      final victim = objectPath(files.first);
      server.faults[victim] = [const StatusFault(429, retryAfter: '300')];
      final production = active.value;
      final overlay = applier();
      final applying = overlay.apply(await frame());
      while (!server.objectRequests.any((r) => r.path == victim)) {
        await Future<void>.delayed(const Duration(milliseconds: 5));
      }
      await overlay.discard().timeout(const Duration(seconds: 30));
      final result = await applying;
      expect(result.refused, isTrue);
      expect(result.error, _code(PluxErrorCode.syncFailed));
      expect(active.value, same(production));
      expect(Directory('${dir.path}/dev-session').existsSync(), isFalse);
      // The next session's frames wait again.
      server.faults[victim] = [const StatusFault(429, retryAfter: '1')];
      expect((await overlay.apply(await frame())).error, isNull);
    });

    test('a file this device may not have, and a device that gets no token, '
        'refuse the frame without naming a credential '
        '[DEV-010] [DEP-041] [SEC-021]', () async {
      final victim = objectPath(files.first);
      server.deniedObjects.add(victim);
      final production = active.value;
      final denied = await applier().apply(await frame());
      expect(denied.error, _code(PluxErrorCode.syncFailed));
      final sent = server.objectRequests.where((r) => r.path == victim);
      expect(sent, hasLength(1), reason: 'a 404 with credentials is final');
      expect('${denied.error}', isNot(contains(sent.single.token)));
      expect('${denied.error}', isNot(contains(sent.single.proof)));

      server.objectRequests.clear();
      server.faults['/plux.v1.DeviceService/RegisterAttestedDevice'] = [
        const StatusFault(403, code: 'permission_denied'),
      ];
      final refused = await applier().apply(await frame());
      expect(refused.error, _code(PluxErrorCode.syncFailed));
      expect(server.objectRequests, isEmpty, reason: 'never asked without');
      expect(active.value, same(production));
    });
  });

  test('an asset file that does not match its signed hash refuses the frame and changes nothing [SEC-052]', () async {
    final (changed, _) = _changedLoans();
    final victim = filesOf([app, changed]).first;
    server.serveObject('assets', Uint8List.fromList([1, 2, 3]), name: victim);
    final production = active.value;
    final result = await applier().apply(
      await _bundle(
        signer: devPair,
        keyId: 'dev-1',
        sequence: 7,
        app: app,
        plugin: changed,
        supply: {changed},
      ),
    );
    expect(result.error, _code(PluxErrorCode.assetHashMismatch));
    expect(result.refused, isTrue);
    expect(active.value, same(production));
    expect(
      ReleaseStore.open('${dir.path}/dev-session')
          .hasObject(ObjectKind.assets, victim),
      isFalse,
    );
  });

  test('a valid dev bundle is applied and switches the active release [DEV-010] [SEC-052]', () async {
    final (changed, pageId) = _changedLoans();
    final production = active.value!;
    final result = await applier().apply(
      await _bundle(
        signer: devPair,
        keyId: 'dev-1',
        sequence: 7,
        app: app,
        plugin: changed,
        supply: {changed},
      ),
    );
    expect(result.error, isNull);
    expect(result.pagesApplied, [pageId]);
    expect(result.scopesReset, isEmpty);
    expect(active.value, isNot(same(production)));
    expect(active.value!.sequence, 7);
    expect(active.value!.record.bundles.map((b) => b.hash).toSet(), {
      _hash(app),
      _hash(changed),
    });
    // The overlay holds the release in a store of its own.
    final overlay = ReleaseStore.open('${dir.path}/dev-session');
    expect(overlay.pointer.active, 7);
    expect(ReleaseStore.open(dir.path).pointer.active, 5);
  });

  test('a signature that does not verify is PLX-9230 and writes nothing [DEV-010] [SEC-052]', () async {
    final (changed, _) = _changedLoans();
    final (_, other) = await _key('dev-1');
    final production = active.value;
    final result = await applier().apply(
      await _bundle(
        signer: other,
        keyId: 'dev-1',
        sequence: 7,
        app: app,
        plugin: changed,
        supply: {changed},
      ),
    );
    expect(result.error, _code(PluxErrorCode.devBundleSignatureInvalid));
    expect(result.refused, isTrue);
    expect(active.value, same(production));
    expect(Directory('${dir.path}/dev-session').existsSync(), isFalse);
  });

  test('a bundle that does not match its signed hash is PLX-9230 and writes nothing [SEC-052]', () async {
    final (changed, _) = _changedLoans();
    final bundle = await _bundle(
      signer: devPair,
      keyId: 'dev-1',
      sequence: 7,
      app: app,
      plugin: changed,
      supply: {changed},
    );
    final tampered = Uint8List.fromList(changed);
    final page = BundleContainer.parse(tampered).ofKind(SectionKind.page).first;
    tampered[page.data.offsetInBytes + page.data.length ~/ 2] ^= 1;
    final result = await applier().apply(
      DevBundle(
        sequence: bundle.sequence,
        manifest: bundle.manifest,
        sections: {'sha256:${_hash(changed)}': tampered},
      ),
    );
    expect(result.error, _code(PluxErrorCode.devBundleSignatureInvalid));
    expect(Directory('${dir.path}/dev-session').existsSync(), isFalse);
  });

  test('production root keys do not verify a dev bundle [SEC-056]', () async {
    final (changed, _) = _changedLoans();
    final (production, _) = await _key('prod-1');
    final result = await applier(keys: [production]).apply(
      await _bundle(
        signer: devPair,
        keyId: 'dev-1',
        sequence: 7,
        app: app,
        plugin: changed,
        supply: {changed},
      ),
    );
    expect(result.error, _code(PluxErrorCode.devBundleSignatureInvalid));
    expect(Directory('${dir.path}/dev-session').existsSync(), isFalse);
  });

  test('a manifest without development_session is refused by the dev path [SEC-056]', () async {
    final (changed, _) = _changedLoans();
    final result = await applier().apply(
      await _bundle(
        signer: devPair,
        keyId: 'dev-1',
        sequence: 7,
        app: app,
        plugin: changed,
        supply: {changed},
        session: false,
      ),
    );
    expect(result.error, _code(PluxErrorCode.devBundleSignatureInvalid));
    expect(Directory('${dir.path}/dev-session').existsSync(), isFalse);
  });

  test('production verification refuses a manifest carrying development_session [SEC-056]', () async {
    final (changed, _) = _changedLoans();
    final bundle = await _bundle(
      signer: devPair,
      keyId: 'dev-1',
      sequence: 7,
      app: app,
      plugin: changed,
    );
    final envelope =
        jsonDecode(utf8.decode(bundle.manifest)) as Map<String, Object?>;
    final signed = base64.decode(envelope['signed']! as String);
    final sigs = [
      for (final s
          in (envelope['signatures']! as List<Object?>)
              .cast<Map<String, Object?>>())
        DocumentSignature.fromJson(s),
    ];
    VerificationContext context({required bool development}) =>
        VerificationContext(
          keys: [devKey],
          app: 'demo',
          environment: 'dev',
          channel: 'main',
          now: DateTime.utc(2026, 10, 23, 11),
          highestAccepted: 0,
          runtimeVersion: '99.0.0',
          supportsFeature: (_) => true,
          development: development,
        );
    // Signed and valid, yet a release context refuses it.
    await expectLater(
      verifyManifest(signed, sigs, context(development: false)),
      throwsA(_code(PluxErrorCode.manifestSignatureInvalid)),
    );
    final m = await verifyManifest(signed, sigs, context(development: true));
    expect(m.developmentSession?.sessionId, 's1');
    expect(m.developmentSession?.sequenceSpace, 1);
  });

  test('a replayed or older sequence is refused [SEC-055]', () async {
    final (changed, _) = _changedLoans();
    final a = applier();
    Future<DevApplyResult> push(int sequence) async => a.apply(
      await _bundle(
        signer: devPair,
        keyId: 'dev-1',
        sequence: sequence,
        app: app,
        plugin: changed,
        supply: {changed},
      ),
    );
    expect((await push(7)).error, isNull);
    expect((await push(7)).error, isNotNull);
    expect((await push(6)).error, isNotNull);
    expect((await push(8)).error, isNull);
    expect(active.value!.sequence, 8);
  });

  test('compatible state is kept and an incompatible scope is reset and reported [DEV-010]', () async {
    final (changed, pageId) = _changedLoans();
    final a = applier();
    final first = await a.apply(
      await _bundle(
        signer: devPair,
        keyId: 'dev-1',
        sequence: 7,
        app: app,
        plugin: changed,
        supply: {changed},
      ),
    );
    expect(first.scopesReset, isEmpty);
    expect(first.error, isNull);
    expect(resets, isEmpty);

    final second = await a.apply(
      await _bundle(
        signer: devPair,
        keyId: 'dev-1',
        sequence: 8,
        app: app,
        plugin: changed,
        incompatible: {
          pageId: ['page.count', 'page.label', 'page.nothing', 'session'],
        },
      ),
    );
    expect(second.refused, isFalse);
    // The scopes the page declares, as the compiler names them.
    expect(second.scopesReset, ['$pageId/page.count', '$pageId/page.label']);
    expect(second.error, _code(PluxErrorCode.hotApplyRefused));
    expect(resets.single.$1, pageId);
    expect(resets.single.$2, ['page.count', 'page.label']);
    // Nothing of the second bundle changed a page.
    expect(second.pagesApplied, isEmpty);
    expect(active.value!.sequence, 8);
  });

  test(
    'discard restores the production release and removes the overlay [DEV-010]',
    () async {
      final (changed, _) = _changedLoans();
      final a = applier();
      await a.apply(
        await _bundle(
          signer: devPair,
          keyId: 'dev-1',
          sequence: 7,
          app: app,
          plugin: changed,
          supply: {changed},
        ),
      );
      expect(active.value!.sequence, 7);
      await a.discard();
      expect(active.value!.sequence, 5);
      expect(Directory('${dir.path}/dev-session').existsSync(), isFalse);
    },
  );

  test(
    'the production store is not touched by apply and discard [SEC-056]',
    () async {
      final (changed, _) = _changedLoans();
      final before = _files(dir.path);
      final a = applier();
      await a.apply(
        await _bundle(
          signer: devPair,
          keyId: 'dev-1',
          sequence: 7,
          app: app,
          plugin: changed,
          supply: {changed},
        ),
      );
      expect(_files(dir.path), before);
      await a.discard();
      expect(_files(dir.path), before);
    },
  );

  group('kept dev bundles (ADR-0118)', () {
    late _Secrets secrets;
    setUp(() => secrets = _Secrets());

    DevKeep keep() => DevKeep(
      name: 'Demo',
      secrets: secrets,
      keyName: 'dk-dev-kept.demo.dev',
    );

    String kept() => '${dir.path}/dev-session/kept';

    /// The Dev app applies sequence 7 and its session ends.
    Future<Uint8List> keepSeven({DateTime Function()? clock}) async {
      final (changed, _) = _changedLoans();
      final a = applier(keep: keep(), clock: clock);
      final result = await a.apply(
        await _bundle(
          signer: devPair,
          keyId: 'dev-1',
          sequence: 7,
          app: app,
          plugin: changed,
          supply: {changed},
          expires: '2026-12-01T00:00:00Z',
        ),
      );
      expect(result.error, isNull);
      await a.discard();
      return changed;
    }

    DateTime receivedOn() => DateTime.utc(2026, 11, 30);

    test('the Dev app keeps the set it applied, sealed, and stays on it when the session ends [DEV-004] [SEC-053]', () async {
      final production = _files(dir.path);
      final changed = await keepSeven(clock: receivedOn);
      // Still the set Studio sent, not the (absent) production release.
      expect(active.value!.sequence, 7);
      expect(() => active.value!.bundle('loans'), returnsNormally);
      expect(active.value!.record.assets, isNotEmpty);
      // No plain bundle stays on disk once the session is over...
      expect(
        Directory('${dir.path}/dev-session/objects/bundles').listSync(),
        isEmpty,
      );
      // ...and the kept copy is sealed under a key the platform holds.
      final files = Directory(kept())
          .listSync(recursive: true)
          .whereType<File>();
      expect(files, isNotEmpty);
      for (final f in files) {
        for (final plain in [app, changed]) {
          expect(
            _holds(f.readAsBytesSync(), Uint8List.sublistView(plain, 0, 48)),
            isFalse,
            reason: '${f.path} holds a plain bundle',
          );
        }
      }
      expect(secrets.values.keys, ['dk-dev-kept.demo.dev']);
      // The production store is never written (SEC-056).
      expect(_files(dir.path), production);
    });

    test('a kept app opens again without Studio, verified again under the trusted key [DEV-004] [SEC-052]', () async {
      final changed = await keepSeven(clock: receivedOn);
      // A new launch of the Dev app: no release, no session.
      final launch = ValueNotifier<ActiveRelease?>(null);
      final opened = await applier(keep: keep(), on: launch).openKept();
      expect(opened?.sequence, 7);
      expect(opened?.name, 'Demo');
      expect(opened?.appId, 'demo');
      expect(launch.value!.sequence, 7);
      expect(launch.value!.record.bundles.map((b) => b.hash).toSet(), {
        _hash(app),
        _hash(changed),
      });
      expect(() => launch.value!.bundle('loans'), returnsNormally);
      expect(() => launch.value!.bundle(''), returnsNormally);
    });

    test('nothing kept opens nothing [DEV-004]', () async {
      final launch = ValueNotifier<ActiveRelease?>(null);
      expect(await applier(keep: keep(), on: launch).openKept(), isNull);
      expect(launch.value, isNull);
    });

    test('a kept set the trusted key does not verify is refused and deleted [DEV-004] [SEC-052] [SEC-056]', () async {
      await keepSeven(clock: receivedOn);
      final (other, _) = await _key('dev-1');
      final launch = ValueNotifier<ActiveRelease?>(null);
      await expectLater(
        applier(keys: [other], keep: keep(), on: launch).openKept(),
        throwsA(_code(PluxErrorCode.devBundleSignatureInvalid)),
      );
      expect(launch.value, isNull);
      expect(Directory(kept()).existsSync(), isFalse);
    });

    test('an altered kept bundle is refused and deleted [SEC-052]', () async {
      await keepSeven(clock: receivedOn);
      final victim = Directory('${kept()}/bundles')
          .listSync()
          .whereType<File>()
          .first;
      final bytes = victim.readAsBytesSync();
      bytes[bytes.length ~/ 2] ^= 1;
      victim.writeAsBytesSync(bytes);
      final launch = ValueNotifier<ActiveRelease?>(null);
      await expectLater(
        applier(keep: keep(), on: launch).openKept(),
        throwsA(_code(PluxErrorCode.devBundleSignatureInvalid)),
      );
      expect(launch.value, isNull);
      expect(Directory(kept()).existsSync(), isFalse);
    });

    test(
      'without its key a kept set does not open, and is deleted [DEV-004]',
      () async {
        await keepSeven(clock: receivedOn);
        secrets.values.clear();
        await expectLater(
          applier(keep: keep()).openKept(),
          throwsA(_code(PluxErrorCode.devBundleSignatureInvalid)),
        );
        expect(Directory(kept()).existsSync(), isFalse);
      },
    );

    test('a kept set opens after its session expired, as of when the phone received it [DEV-004]', () async {
      await keepSeven(clock: receivedOn);
      final launch = ValueNotifier<ActiveRelease?>(null);
      final opened = await applier(
        keep: keep(),
        on: launch,
        clock: () => DateTime.utc(2027, 3, 1),
      ).openKept();
      expect(opened?.sequence, 7);
      // Live, the same manifest is past its expiry and refused.
      final (changed, _) = _changedLoans();
      final late = await applier(clock: () => DateTime.utc(2027, 3, 1)).apply(
        await _bundle(
          signer: devPair,
          keyId: 'dev-1',
          sequence: 7,
          app: app,
          plugin: changed,
          supply: {changed},
          expires: '2026-12-01T00:00:00Z',
        ),
      );
      expect(late.refused, isTrue);
    });

    test('joining a session later continues live, and its dev bundles replace the kept set [DEV-004]', () async {
      await keepSeven(clock: receivedOn);
      final launch = ValueNotifier<ActiveRelease?>(null);
      final opened = await applier(keep: keep(), on: launch).openKept();
      expect(opened?.sequence, 7);
      // The new session's first bundle, in its own sequence space.
      final live = applier(keep: keep(), on: launch);
      final result = await live.apply(
        await _bundle(
          signer: devPair,
          keyId: 'dev-1',
          sequence: 1,
          app: app,
          plugin: loans,
          supply: {app, loans},
        ),
      );
      expect(result.error, isNull);
      expect(launch.value!.sequence, 1);
      await live.discard();
      expect(launch.value!.sequence, 1);
      final again = ValueNotifier<ActiveRelease?>(null);
      final reopened = await applier(keep: keep(), on: again).openKept();
      expect(reopened?.sequence, 1);
      expect(again.value!.record.bundles.map((b) => b.hash).toSet(), {
        _hash(app),
        _hash(loans),
      });
      // Only the bundles of the kept set stay sealed.
      expect(Directory('${kept()}/bundles').listSync(), hasLength(2));
    });

    test(
      'the kept set counts against the store quota [DEV-004] [LIM-001]',
      () async {
        await keepSeven(clock: receivedOn);
        final (changed, _) = _changedLoans();
        Future<DevApplyResult> push(int quota) async {
          final a = applier(keep: keep(), diskQuota: quota);
          final result = await a.apply(
            await _bundle(
              signer: devPair,
              keyId: 'dev-1',
              sequence: 1,
              app: app,
              plugin: changed,
              supply: {app, changed},
            ),
          );
          // The set is kept after the result is reported (ADR-0118): the
          // session ends, so that nothing still writes into the store when
          // the test goes on or its directory is deleted (row 412).
          await a.discard();
          return result;
        }

        // Too small for anything.
        expect((await push(1)).error, _code(PluxErrorCode.diskQuotaExceeded));
        // What the overlay's store holds, the frame, and the kept set.
        final held = ReleaseStore.open('${dir.path}/dev-session').keptUsage();
        final frame = app.length + changed.length;
        final k = _bytesUnder(kept());
        expect(k, greaterThan(0));
        // Room for the store and the frame, not for the kept set as well.
        final over = await push(held + frame + k - 1);
        expect(over.error, _code(PluxErrorCode.diskQuotaExceeded));
        // The kept set is as it was.
        final opened = await applier(
          keep: keep(),
          on: ValueNotifier(null),
        ).openKept();
        expect(opened?.sequence, 7);
        expect((await push(held + frame + k)).error, isNull);
        // The set the push applied, within the quota, is the kept one now.
        expect(readDevKeptAbout('${dir.path}/dev-session')?.sequence, 1);
      },
    );

    test('kept apps are listed, and forgetting one deletes its set, its stores and its key [DEV-004]', () async {
      await keepSeven(clock: receivedOn);
      Directory('${base.path}/other/dev/main/plux-state')
          .createSync(recursive: true);
      secrets.values['dk-dev-kept.other.dev'] = 'k';
      final listed = await keptDevAppsIn(base.path);
      expect(listed, hasLength(1));
      final demo = listed.single;
      expect(demo.appId, 'demo');
      expect(demo.environment, 'dev');
      expect(demo.channel, 'main');
      expect(demo.name, 'Demo');
      expect(demo.sequence, 7);
      expect(demo.updatedAt, isNotNull);

      await forgetDevAppsIn(base.path, secrets, appId: 'demo');
      expect(Directory('${base.path}/demo').existsSync(), isFalse);
      expect(secrets.values.keys, ['dk-dev-kept.other.dev']);
      expect(Directory('${base.path}/other').existsSync(), isTrue);
      expect(await keptDevAppsIn(base.path), isEmpty);

      // Signing the phone out forgets every app.
      await forgetDevAppsIn(base.path, secrets);
      expect(Directory('${base.path}/other').existsSync(), isFalse);
      expect(secrets.values, isEmpty);
    });
  });
}
