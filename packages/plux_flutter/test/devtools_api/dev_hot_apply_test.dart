// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// A dev session from the frame on the wire to the page on screen
/// (`DEV-010`, ADR-0087, ADR-0089): the socket and the background isolate,
/// the runtime's applier and the page that shows, with only the server
/// faked.
library;

import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:cryptography/cryptography.dart' show SimpleKeyPair;
import 'package:cryptography/dart.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/plux_flutter.dart';
import 'package:plux_flutter/src/verify/jcs.dart';
import 'package:plux_flutter/src/verify/manifest.dart' show hexEncode;

import '../support/compile.dart';
import '../support/harness.dart';
import '../sync/fake_server.dart';

/// The page the project's route `home` shows.
const _home = '01f0c450-6c00-7000-8000-000000000504';

/// How long the device may take to connect or to answer a frame.
const _patience = Duration(seconds: 10);

final _ed = DartEd25519(sha512: const DartSha512());

/// The hash a manifest names a bundle by: its header's (BND-005).
String _hash(Uint8List bundle) =>
    'sha256:${hexEncode(Uint8List.sublistView(bundle, 16, 48))}';

/// The session's side of a dev session with one device.
final class _Session {
  _Session(FakePluxServer server) {
    server.intercept = _handle;
  }

  late final SimpleKeyPair _key;
  late final PluxPublicKey publicKey;

  /// The events the device sent, in order.
  final List<Map<String, Object?>> events = [];
  final Completer<WebSocket> _socket = Completer();
  var _frames = 0;

  Future<void> init() async {
    _key = await _ed.newKeyPairFromSeed(List.filled(32, 4));
    publicKey = PluxPublicKey(
      keyId: 'dev-1',
      algorithm: 'ed25519',
      role: 'targets',
      publicKey: Uint8List.fromList((await _key.extractPublicKey()).bytes),
    );
  }

  Future<bool> _handle(HttpRequest req) async {
    switch (req.uri.path) {
      case '/plux.v1.DevSessionService/Pair':
        await req.drain<void>();
        req.response
          ..headers.contentType = ContentType.json
          ..write(
            jsonEncode({
              'sessionId': 's1',
              'deviceId': 'd1',
              'socketTicket': 'ticket',
            }),
          );
        await req.response.close();
        return true;
      case '/dev/socket':
        final ws = await WebSocketTransformer.upgrade(req);
        ws.listen((m) {
          final frame = jsonDecode(m as String) as Map<String, Object?>;
          if (frame['event'] case final Map<String, Object?> e) events.add(e);
        });
        _socket.complete(ws);
        return true;
    }
    return false;
  }

  /// Sends [bundles], by plugin key, as bundle [number], with
  /// [incompatible] as the frame's `incompatibleScopes`, and returns what
  /// the device answers: its `hotApply` event and its error, if any. A
  /// [broken] frame carries a bundle that is not the signed one.
  Future<(Map<String, Object?>, Map<String, Object?>?)> push(
    int number,
    Map<String, Uint8List> bundles, {
    Object? incompatible,
    bool broken = false,
  }) async {
    Map<String, Object?> ref(Uint8List d, Map<String, Object?> more) => {
      'hash': _hash(d),
      'size': d.length,
      'requiredFeatures': <String>[],
      'minRuntime': '0.0.0',
      ...more,
    };
    final signed = utf8.encode(
      canonicalJson({
        'type': 'manifest',
        'specVersion': 1,
        'role': 'targets',
        'app': FakePluxServer.app,
        'environment': FakePluxServer.environment,
        'channel': FakePluxServer.channel,
        'releaseSequence': number,
        'issuedAt': '2026-10-23T10:00:00Z',
        'expires': '2099-01-01T00:00:00Z',
        'appBundle': ref(bundles['']!, {}),
        'plugins': [
          for (final e in bundles.entries)
            if (e.key.isNotEmpty) ref(e.value, {'key': e.key, 'version': 1}),
        ],
        'control': {'killSwitches': <String>[]},
        'developmentSession': {'sessionId': 's1', 'sequenceSpace': 1},
      }),
    );
    final sig = await _ed.sign(signed, keyPair: _key);
    final manifest = utf8.encode(
      jsonEncode({
        'signed': base64.encode(signed),
        'signatures': [
          {
            'keyid': publicKey.keyId,
            'alg': 'ed25519',
            'sig': base64.encode(sig.bytes),
          },
        ],
      }),
    );
    final seen = events.length;
    (await _socket.future.timeout(_patience)).add(
      jsonEncode({
        'sequence': '${++_frames}',
        'bundle': {
          'bundleSequence': '$number',
          'manifest': base64.encode(manifest),
          'sections': {
            for (final d in bundles.values)
              _hash(d): base64.encode(
                broken ? (Uint8List.fromList(d)..[d.length - 1] ^= 1) : d,
              ),
          },
          'incompatibleScopes': ?incompatible,
        },
      }),
    );
    final late = DateTime.now().add(_patience);
    int answer() => events.indexWhere((e) => e['hotApply'] != null, seen);
    while (answer() < 0) {
      if (DateTime.now().isAfter(late)) fail('the device answered nothing');
      await Future<void>.delayed(const Duration(milliseconds: 10));
    }
    await Future<void>.delayed(const Duration(milliseconds: 50));
    // The error, if any, is the event right after it; one that comes later
    // is the app's own, such as a sync that found no release.
    final at = answer();
    final next = at + 1 < events.length ? events[at + 1]['error'] : null;
    return (
      events[at]['hotApply']! as Map<String, Object?>,
      (next as Map<String, Object?>?)?['error'] as Map<String, Object?>?,
    );
  }
}

void main() {
  late Harness h;
  late _Session session;
  late PluxDevPairing pairing;

  /// The project as it stands, and as a session edits it: a text of the
  /// page, and an entry stored for the session instead of kept in memory.
  late Map<String, Uint8List> first;
  late Map<String, Uint8List> text;
  late Map<String, Uint8List> stored;

  void page(String dir, void Function(Map<String, Object?> doc) edit) =>
      editJson('$dir/plugins/notes/pages/home.page.json', edit);

  void retitle(Map<String, Object?> doc) {
    final root = doc['root']! as Map<String, Object?>;
    final slots = root['slots']! as Map<String, Object?>;
    final body = slots['body']! as Map<String, Object?>;
    for (final n in body['children']! as List<Object?>) {
      final node = n! as Map<String, Object?>;
      if (node['testId'] == 'count') {
        (node['props']! as Map<String, Object?>)['data'] = {
          r'$expr': '"counted " + string(page.count)',
        };
      }
    }
  }

  void store(Map<String, Object?> doc) {
    for (final e in doc['state']! as List<Object?>) {
      final entry = e! as Map<String, Object?>;
      if (entry['name'] == 'label') entry['persistence'] = 'session';
    }
  }

  setUp(() async {
    h = await Harness.create();
    session = _Session(h.server);
  });
  tearDown(() => h.close());

  /// Runs [work] in real time and fails the test at once when it fails or
  /// takes too long, where `runAsync` alone reports the error and goes on.
  Future<T> real<T extends Object>(
    WidgetTester tester,
    Future<T> Function() work,
  ) async {
    final done = await tester.runAsync(
      () => work().timeout(const Duration(seconds: 40)),
    );
    if (done == null) fail('${tester.takeException()}');
    return done;
  }

  Future<(Map<String, Object?>, Map<String, Object?>?)> push(
    WidgetTester tester,
    int number,
    Map<String, Uint8List> bundles, {
    Object? incompatible,
    bool broken = false,
  }) async {
    final answer = await real(
      tester,
      () => session.push(
        number,
        bundles,
        incompatible: incompatible,
        broken: broken,
      ),
    );
    await settle(tester);
    return answer;
  }

  Future<void> start(WidgetTester tester) async {
    // The binding answers every HTTP request with 400; the device registers
    // and pairs with the fake server over the loopback.
    final http = HttpOverrides.current;
    HttpOverrides.global = null;
    addTearDown(() => HttpOverrides.global = http);
    tester.view
      ..physicalSize = const Size(800, 1600)
      ..devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await real(tester, () async {
      await session.init();
      first = await compileDocuments('state', (_) {});
      text = await compileDocuments('state', (d) => page(d, retitle));
      stored = await compileDocuments(
        'state',
        (d) => page(d, (doc) {
          retitle(doc);
          store(doc);
        }),
      );
      return h.startFrom(first['']!, {'notes': first['notes']!});
    });
    await tester.pumpWidget(
      const MaterialApp(home: PluxScope(child: PluxView('home'))),
    );
    await settle(tester);
    pairing = await real(
      tester,
      () => Plux.pairDevSession('ABCD-2345', devRootKeys: [session.publicKey]),
    );
    addTearDown(() => pairing.close());
    // The session's draft as it stands.
    final (_, error) = await push(tester, 1, first);
    expect(error, isNull);
  }

  Future<void> tap(WidgetTester tester, String label) async {
    await tester.tap(find.text(label));
    await settle(tester);
  }

  testWidgets(
    'an edit keeps what the page holds and resets the scopes its frame names [DEV-010]',
    (tester) async {
      await start(tester);
      await tap(tester, 'inc');
      await tap(tester, 'label');
      expect(find.text('count 1'), findsOneWidget);
      expect(find.text('label b'), findsOneWidget);

      final (kept, none) = await push(tester, 2, text);
      expect(find.text('counted 1'), findsOneWidget);
      expect(find.text('total 1'), findsOneWidget);
      expect(find.text('label b'), findsOneWidget);
      expect(kept['scopesReset'], isEmpty);
      expect(none, isNull);

      final (reset, warning) = await push(
        tester,
        3,
        stored,
        incompatible: {
          _home: {
            'scopes': ['page.label'],
          },
        },
      );
      expect(find.text('label a'), findsOneWidget);
      expect(find.text('counted 1'), findsOneWidget);
      expect(reset['scopesReset'], ['$_home/page.label']);
      expect(warning?['code'], PluxErrorCode.hotApplyRefused.id);
    },
  );

  testWidgets(
    'a scope the frame names is reset though its entry looks the same; the rest is kept [DEV-010]',
    (tester) async {
      await start(tester);
      await tap(tester, 'inc');
      await tap(tester, 'label');
      final (reset, warning) = await push(
        tester,
        2,
        text,
        incompatible: {
          _home: {
            'scopes': ['page.count'],
          },
        },
      );
      expect(find.text('counted 0'), findsOneWidget);
      expect(find.text('label b'), findsOneWidget);
      expect(reset['scopesReset'], ['$_home/page.count']);
      expect(warning?['code'], PluxErrorCode.hotApplyRefused.id);
    },
  );

  testWidgets(
    'a scope no page declares, and one of another form, is ignored [DEV-010]',
    (tester) async {
      await start(tester);
      await tap(tester, 'inc');
      var number = 1;
      for (final incompatible in <Object>[
        {
          _home: {
            'scopes': ['page.nothing', 'count', 'app', 7, null],
          },
          'no-page': {
            'scopes': ['page.count'],
          },
          '01f0c450-6c00-7000-8000-0000000005ff': {
            'scopes': ['page.count'],
          },
        },
        {
          _home: {'scopes': 'page.count'},
        },
        {
          _home: ['page.count'],
        },
        {_home: null},
        ['page.count'],
        'page.count',
      ]) {
        final (answer, error) = await push(
          tester,
          ++number,
          number.isEven ? text : first,
          incompatible: incompatible,
        );
        expect(answer['scopesReset'], isEmpty, reason: '$incompatible');
        expect(error, isNull, reason: '$incompatible');
        expect(
          find.text(number.isEven ? 'counted 1' : 'count 1'),
          findsOneWidget,
          reason: '$incompatible',
        );
      }
    },
  );

  testWidgets(
    'the scopes of a refused frame are reset by the next that applies [DEV-010]',
    (tester) async {
      await start(tester);
      await tap(tester, 'inc');
      await tap(tester, 'label');
      final (_, refused) = await push(
        tester,
        2,
        text,
        incompatible: {
          _home: {
            'scopes': ['page.count'],
          },
        },
        broken: true,
      );
      expect(refused?['code'], PluxErrorCode.devBundleSignatureInvalid.id);
      expect(find.text('count 1'), findsOneWidget);

      final (reset, warning) = await push(tester, 3, text);
      expect(find.text('counted 0'), findsOneWidget);
      expect(find.text('label b'), findsOneWidget);
      expect(reset['scopesReset'], ['$_home/page.count']);
      expect(warning?['code'], PluxErrorCode.hotApplyRefused.id);

      final (after, none) = await push(tester, 4, first);
      expect(after['scopesReset'], isEmpty);
      expect(none, isNull);
    },
  );

  testWidgets('a page its guards entered keeps what it holds [DEV-010]', (
    tester,
  ) async {
    await start(tester);
    await tap(tester, 'inc');
    void guard(String dir) {
      const id = '01f0c450-6c00-7000-8000-0000000005f0';
      File('$dir/plugins/notes/actions/gate.graph.json').writeAsStringSync(
        jsonEncode({
          'id': id,
          'key': 'gate',
          'kind': 'actionGraph',
          'output': 'GuardResult',
          'schemaVersion': '1.0.0',
          'steps': [
            {
              'action': 'stop',
              'id': 'yes',
              'input': {'result': 'allow'},
            },
          ],
        }),
      );
      page(dir, (doc) {
        doc['routeOptions'] = {
          'guards': [
            {r'$graph': id},
          ],
        };
      });
    }

    late Map<String, Uint8List> guarded;
    late Map<String, Uint8List> edited;
    await real(tester, () async {
      guarded = await compileDocuments('state', guard);
      edited = await compileDocuments('state', (d) {
        guard(d);
        page(d, retitle);
      });
      return true;
    });
    final (_, none) = await push(tester, 2, guarded);
    expect(none, isNull);
    expect(find.text('count 1'), findsOneWidget);
    await tap(tester, 'inc');
    final (_, still) = await push(tester, 3, edited);
    expect(still, isNull);
    expect(find.text('counted 2'), findsOneWidget);
  });

  testWidgets(
    'a release no dev session applied starts its pages afresh [DEV-010] [SYN-004]',
    (tester) async {
      await start(tester);
      await tap(tester, 'inc');
      expect(find.text('count 1'), findsOneWidget);
      await real(tester, () async {
        await pairing.close();
        return true;
      });
      await settle(tester);
      expect(find.text('count 0'), findsOneWidget);
    },
  );
}
