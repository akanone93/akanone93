// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

// A Scrollbar shares a controller with the scroll view it wraps (WGT-002,
// RT-020, build log row 463). mt-scroll's four Scrollbars with
// `thumbVisibility` sit in a page whose own SingleChildScrollView takes the
// PrimaryScrollController and hides it from what it holds; each failed
// Flutter's assertion "A ScrollController is required when
// Scrollbar.thumbVisibility is true" as the page opened, and showed no
// thumb. A horizontal list never inherits the vertical primary controller
// either.

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/plux_flutter.dart';

import '../support/compile.dart';
import '../support/harness.dart';

String _uuid(int n) =>
    '01c0c463-6c00-7000-8f52-${n.toRadixString(16).padLeft(12, '0')}';

/// A 120 × 60 box holding a Scrollbar on [edge], with its thumb always
/// shown, over a list of ten items that scrolls along the edge.
Map<String, Object?> _bar(int id, String edge) => {
  'id': _uuid(id),
  'type': 'SizedBox',
  'props': {'width': 120.0, 'height': 60.0},
  'slots': {
    'child': {
      'id': _uuid(id + 1),
      'type': 'Scrollbar',
      'props': {'scrollbarOrientation': edge, 'thumbVisibility': true},
      'slots': {
        'child': {
          'id': _uuid(id + 2),
          'type': 'ListView',
          'props': {
            'items': {
              r'$expr':
                  '[${[for (var i = 0; i < 10; i++) '"$edge $i"'].join(', ')}]',
            },
            if (edge == 'top' || edge == 'bottom')
              'scrollDirection': 'horizontal',
          },
          'slots': {
            'item': {
              'id': _uuid(id + 3),
              'type': 'Text',
              'props': {
                'data': {r'$expr': 'item'},
              },
            },
          },
        },
      },
    },
  },
};

/// mt-scroll's shape: the page scrolls in a SingleChildScrollView.
final Map<String, Object?> _bars = {
  'id': _uuid(1),
  'key': 'bars',
  'kind': 'page',
  'pageKind': 'screen',
  'route': 'bars',
  'schemaVersion': '1.0.0',
  'title': 'bars',
  'root': {
    'id': _uuid(2),
    'type': 'Scaffold',
    'slots': {
      'body': {
        'id': _uuid(3),
        'type': 'SingleChildScrollView',
        'slots': {
          'child': {
            'id': _uuid(4),
            'type': 'Column',
            'children': [
              for (final (i, edge) in [
                'left',
                'right',
                'top',
                'bottom',
              ].indexed)
                _bar(10 + 10 * i, edge),
            ],
          },
        },
      },
    },
  },
};

void main() {
  late Harness h;
  setUp(() async => h = await Harness.create());
  tearDown(() => h.close());

  testWidgets(
    'each Scrollbar of a scrolling page shows its thumb on the list it '
    'wraps, along its edge [WGT-002] [RT-020] (build log row 463)',
    (tester) async {
      final bundles = await tester.runAsync(
        () => compileDocuments('widgets', (dir) {
          addPage(dir, 'gallery', _bars);
        }),
      );
      await tester.runAsync(
        () => h.startFrom(bundles!['']!, {'gallery': bundles['gallery']!}),
      );
      await tester.pumpWidget(
        MaterialApp(home: PluxScope(child: PluxView('bars'))),
      );
      await settle(tester);
      expect(tester.takeException(), isNull);

      final bars = tester.widgetList<Scrollbar>(find.byType(Scrollbar));
      expect(bars, hasLength(4));
      for (final (i, bar) in bars.indexed) {
        final controller = bar.controller;
        expect(controller, isNotNull, reason: 'bar $i');
        expect(controller!.positions, hasLength(1), reason: 'bar $i');
        expect(
          controller.position.axis,
          i < 2 ? Axis.vertical : Axis.horizontal,
          reason: 'bar $i',
        );
      }

      // A horizontal list scrolls its own Scrollbar's controller.
      final top = bars.elementAt(2).controller!;
      await tester.drag(find.text('top 0'), const Offset(-200, 0));
      await settle(tester);
      expect(top.offset, greaterThan(0));
      expect(tester.takeException(), isNull);
      expect(
        h.errors.where((e) => e.code != PluxErrorCode.syncFailed),
        isEmpty,
      );
    },
  );
}
