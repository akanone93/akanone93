// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

// An image named by data as `asset:<key>` (AST-004, build log row 456): an
// API answers a listing's photo as the key of an asset of the app. The
// plugin lists the keys its expressions may choose in dynamicAssets; the
// runtime shows the listed asset, and any other key shows the image's
// error state with a report, never a request and never another asset of
// the release.

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/plux_flutter.dart';
import 'package:plux_flutter/src/assets/image_providers.dart';

import '../support/compile.dart';
import '../support/harness.dart';

String _uuid(int n) =>
    '01c0c464-6c00-7000-8f56-${n.toRadixString(16).padLeft(12, '0')}';

/// An image whose source's url is the page's state entry [entry], with an
/// error slot that says [label] failed.
Map<String, Object?> _image(int id, String label, String entry) => {
  'id': _uuid(id),
  'type': 'Image',
  'props': {
    'semanticLabel': label,
    'width': 20.0,
    'height': 20.0,
    'source': {r'$expr': '{"url": page.$entry}'},
  },
  'slots': {
    'error': {
      'id': _uuid(id + 1),
      'type': 'Text',
      'props': {'data': 'broken $label'},
    },
  },
};

/// A page of three images named by data: a listed key, the key of an asset
/// the release holds but the plugin does not list, and a key of nothing.
final Map<String, Object?> _pictures = {
  'id': _uuid(1),
  'key': 'pictures',
  'kind': 'page',
  'pageKind': 'screen',
  'route': 'pictures',
  'schemaVersion': '1.0.0',
  'title': 'pictures',
  'state': [
    for (final (i, (name, value)) in [
      ('listed', 'asset:dot'),
      ('unlisted', 'asset:check'),
      ('unknown', 'asset:nothing'),
    ].indexed)
      {'id': _uuid(10 + i), 'name': name, 'type': 'string', 'default': value},
  ],
  'root': {
    'id': _uuid(2),
    'type': 'Scaffold',
    'slots': {
      'body': {
        'id': _uuid(3),
        'type': 'Column',
        'children': [
          _image(20, 'listed', 'listed'),
          _image(30, 'unlisted', 'unlisted'),
          _image(40, 'unknown', 'unknown'),
        ],
      },
    },
  },
};

void main() {
  late Harness h;
  setUp(() async => h = await Harness.create());
  tearDown(() => h.close());

  testWidgets('an image named asset:<key> shows the asset its plugin lists in '
      'dynamicAssets; any other key shows the error state, reported and never '
      'fetched [AST-004] (build log row 456)', (tester) async {
    final bundles = await tester.runAsync(
      () => compileDocuments('widgets', (dir) {
        editJson('$dir/plugins/gallery/plugin.json', (d) {
          d['dynamicAssets'] = [
            {'key': 'dot'},
          ];
        });
        addPage(dir, 'gallery', _pictures);
      }),
    );
    await tester.runAsync(
      () => h.startFrom(bundles!['']!, {'gallery': bundles['gallery']!}),
    );
    await tester.pumpWidget(
      MaterialApp(home: PluxScope(child: PluxView('pictures'))),
    );
    await settle(tester);
    expect(tester.takeException(), isNull);

    final listed = tester.widget<Image>(
      find.byWidgetPredicate((w) => w is Image && w.semanticLabel == 'listed'),
    );
    expect((listed.image as ResizeImage).imageProvider, isA<PluxAssetImage>());
    expect(find.text('broken listed'), findsNothing);

    // The SVG `check` is an asset of the release, but not a listed one.
    expect(find.text('broken unlisted'), findsOneWidget);
    expect(find.text('broken unknown'), findsOneWidget);
    final reports = [
      for (final e in h.errors)
        if (e.code != PluxErrorCode.syncFailed) e,
    ];
    expect(
      reports.where((e) => e.code == PluxErrorCode.outboundRequestBlocked),
      isEmpty,
      reason: 'an asset: url is never taken for a request',
    );
    for (final key in ['check', 'nothing']) {
      expect(
        reports.where(
          (e) =>
              e.code == PluxErrorCode.propValueInvalid &&
              e.message.contains('asset:$key'),
        ),
        isNotEmpty,
        reason: 'asset:$key is reported',
      );
    }
    expect(reports.where((e) => e.message.contains('asset:dot')), isEmpty);
  });
}
