// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

// An asset delivered on demand, shown (AST-005, ADR-0122): the baseline and
// every sync leave its file out; the runtime fetches it from Plux storage
// when a widget first shows it, checks it against the SHA-256 the signed
// bundle lists, and keeps it. A media widget names it `asset:<key>`, a key
// its plugin lists in dynamicAssets (AST-004), and gets the stored file;
// any other key is reported and never fetched.

import 'dart:convert';
import 'dart:io';

import 'package:crypto/crypto.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:plux_components/plux_components.dart';
import 'package:plux_flutter/plux_flutter.dart';
import 'package:plux_flutter/src/assets/image_providers.dart';
import 'package:plux_flutter/src/schema/registry.g.dart';

import '../support/compile.dart';
import '../support/harness.dart';

String _uuid(int n) =>
    '01c0c464-6c00-7000-8f57-${n.toRadixString(16).padLeft(12, '0')}';

final _dot = File(
  '../../schema/testdata/documents/widgets/assets/images/dot.png',
).readAsBytesSync();
final _dotHash = sha256.convert(_dot).toString();
final _dotPath = '/v1/objects/assets/${_dotHash.substring(0, 2)}/$_dotHash';

/// The paths the runtime asked of Plux storage; a widget test's own HTTP
/// answers every request with 400, so the objects are served by a mock.
final List<String> _asked = [];

/// The `Authorization` of each request for the image that is not public.
final List<String?> _credentials = [];

http.Client _storage() => MockClient((r) async {
  _asked.add(r.url.path);
  return r.url.path == _dotPath
      ? http.Response.bytes(_dot, 200)
      : http.Response('', 404);
});

/// Plux storage where the image is not public, and the calls that give the
/// device its token, which the runtime makes on its sync isolate.
http.Client _guardedStorage() => MockClient((r) async {
  if (r.url.path == _dotPath) {
    final authorization = r.headers['authorization'];
    _credentials.add(authorization);
    return authorization == 'DPoP plux_dat_dev_1' &&
            r.headers.containsKey('dpop')
        ? http.Response.bytes(_dot, 200)
        : http.Response('', 404);
  }
  final answer = switch (r.url.pathSegments.last) {
    'CreateRegistrationChallenge' => {
      'challenge': base64.encode(List.filled(32, 1)),
      'expiresAt': '2100-01-01T00:00:00Z',
    },
    'RegisterAttestedDevice' => {
      'device': {'id': 'dev_1'},
    },
    'RefreshDeviceToken' => {
      'accessToken': 'plux_dat_dev_1',
      'expiresAt': '2100-01-01T00:00:00Z',
      'tokenType': 'DPoP',
      'assuranceLevel': 'AL0',
    },
    _ => null,
  };
  return answer == null
      ? http.Response('', 404)
      : http.Response(
          jsonEncode(answer),
          200,
          headers: {'content-type': 'application/json'},
        );
});

/// The widget the probe of [_Probe] stands in for.
final int _probed = widgetDescriptors.firstWhere((w) => w.type == 'Divider').id;

/// A page with the image `asset:dot`, named by data, and a divider the
/// tests replace with a probe of the node's services.
final Map<String, Object?> _media = {
  'id': _uuid(1),
  'key': 'media',
  'kind': 'page',
  'pageKind': 'screen',
  'route': 'media',
  'schemaVersion': '1.0.0',
  'title': 'media',
  'state': [
    {'id': _uuid(10), 'name': 'dot', 'type': 'string', 'default': 'asset:dot'},
  ],
  'root': {
    'id': _uuid(2),
    'type': 'Scaffold',
    'slots': {
      'body': {
        'id': _uuid(3),
        'type': 'Column',
        'children': [
          {
            'id': _uuid(20),
            'type': 'Image',
            'props': {
              'semanticLabel': 'dot',
              'width': 20.0,
              'height': 20.0,
              'source': {r'$expr': '{"url": page.dot}'},
            },
            'slots': {
              'error': {
                'id': _uuid(21),
                'type': 'Text',
                'props': {'data': 'broken dot'},
              },
            },
          },
          {'id': _uuid(30), 'type': 'Divider'},
        ],
      },
    },
  },
};

void main() {
  late Harness h;
  setUp(() async {
    _asked.clear();
    _credentials.clear();
    h = await Harness.create();
  });
  tearDown(() => h.close());

  /// Compiles the widgets project with `dot` delivered on demand and listed
  /// in the gallery's dynamicAssets, starts Plux from it and opens the
  /// media page, the divider built by [probe].
  Future<void> open(
    WidgetTester tester, {
    NodeBuilder? probe,
    http.Client Function() storage = _storage,
  }) async {
    final bundles = await tester.runAsync(
      () => compileDocuments('widgets', (dir) {
        editJson('$dir/assets/index.json', (d) {
          for (final a
              in (d['assets']! as List<Object?>).cast<Map<String, Object?>>()) {
            if (a['key'] == 'dot') a['delivery'] = 'onDemand';
          }
        });
        editJson('$dir/plugins/gallery/plugin.json', (d) {
          d['dynamicAssets'] = [
            {'key': 'dot'},
          ];
        });
        addPage(dir, 'gallery', _media);
      }),
    );
    await tester.runAsync(
      () => h.startFrom(
        bundles!['']!,
        {'gallery': bundles['gallery']!},
        client: storage,
        widgetPackages: [
          const PluxComponents(),
          if (probe != null) _Probe({_probed: probe}),
        ],
      ),
    );
    await tester.pumpWidget(
      MaterialApp(home: PluxScope(child: PluxView('media'))),
    );
    await settle(tester);
  }

  int asked() => _asked.where((p) => p == _dotPath).length;

  /// Lets the fetch, its check and the decode finish, at most [rounds]
  /// times, until [done].
  Future<void> until(
    WidgetTester tester,
    bool Function() done, {
    int rounds = 100,
  }) async {
    for (var i = 0; i < rounds && !done(); i++) {
      await tester.runAsync(
        () => Future<void>.delayed(const Duration(milliseconds: 20)),
      );
      await tester.pump();
    }
  }

  Finder image() =>
      find.byWidgetPredicate((w) => w is Image && w.semanticLabel == 'dot');

  testWidgets('an image delivered on demand is not in the baseline; it is '
      'fetched from Plux storage when it first shows, checked, shown and '
      'kept, so it is fetched once [AST-005]', (tester) async {
    await open(tester);
    final release = h.runtime.active.value!;
    expect(release.assetPath(_dotHash), isNull, reason: 'not in the baseline');

    final shown = tester.widget<Image>(image());
    expect(
      (shown.image as ResizeImage).imageProvider,
      isA<PluxOnDemandImage>(),
    );
    RawImage raw() => tester.widget<RawImage>(
      find.descendant(of: image(), matching: find.byType(RawImage)),
    );
    await until(tester, () => raw().image != null);
    expect(raw().image, isNotNull, reason: 'decoded from the fetched file');
    expect(find.text('broken dot'), findsNothing);
    expect(asked(), 1);
    final path = release.onDemandPath(_dotHash);
    expect(path, isNotNull);
    expect(sha256.convert(File(path!).readAsBytesSync()).toString(), _dotHash);

    // Shown again, the image is the stored file: no second request.
    await tester.pumpWidget(const SizedBox());
    await tester.pumpWidget(
      MaterialApp(home: PluxScope(child: PluxView('media'))),
    );
    await settle(tester);
    expect(
      (tester.widget<Image>(image()).image as ResizeImage).imageProvider,
      isA<PluxAssetImage>(),
    );
    expect(asked(), 1);
    expect([
      for (final e in h.errors)
        if (e.code != PluxErrorCode.syncFailed) e,
    ], isEmpty);
  });

  testWidgets('an image that is not public is fetched with the credentials '
      'the sync isolate gives and shown [AST-005] [DEP-041]', (tester) async {
    // Another test's page may have shown the same image.
    imageCache
      ..clear()
      ..clearLiveImages();
    await open(tester, storage: _guardedStorage);
    final release = h.runtime.active.value!;
    RawImage raw() => tester.widget<RawImage>(
      find.descendant(of: image(), matching: find.byType(RawImage)),
    );
    await until(tester, () => raw().image != null);
    expect(
      release.onDemandPath(_dotHash),
      isNotNull,
      reason: 'asked with $_credentials; reported ${h.errors}',
    );
    expect(_credentials, [null, 'DPoP plux_dat_dev_1']);
    expect(raw().image, isNotNull, reason: 'decoded from the fetched file');
  });

  testWidgets('a media widget gets the stored file of the listed asset '
      'asset:<key>, fetched on demand and checked; any other key is '
      'reported as PLX-4002 and never fetched [AST-005] [AST-004]', (
    tester,
  ) async {
    final log = <String, String?>{};
    const urls = ['asset:dot', 'asset:check', 'asset:nothing', 'asset:'];
    await open(
      tester,
      probe: (c) => TextButton(
        onPressed: () async {
          for (final url in urls) {
            log[url] = await c.assetFile(url);
          }
        },
        child: const Text('probe'),
      ),
    );
    await tester.tap(find.text('probe'));
    await until(tester, () => log.length == urls.length);
    final release = h.runtime.active.value!;
    expect(log['asset:dot'], release.onDemandPath(_dotHash));
    expect(log['asset:dot'], isNotNull);
    expect(asked(), 1);
    for (final url in urls.skip(1)) {
      expect(log[url], isNull, reason: url);
      expect(
        h.errors.where(
          (e) =>
              e.code == PluxErrorCode.propValueInvalid &&
              e.message.contains('the media $url is not'),
        ),
        isNotEmpty,
        reason: '$url is reported',
      );
    }
    expect(_asked.where((p) => p.startsWith('/v1/objects/assets/')), [
      _dotPath,
    ], reason: 'nothing but the listed asset is fetched');
  });
}

final class _Probe implements PluxWidgetPackage {
  const _Probe(this.builders);

  @override
  String get name => 'probe';

  @override
  final Map<int, NodeBuilder> builders;
}
