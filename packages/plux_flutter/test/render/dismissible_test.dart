// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

// A dismissed Dismissible leaves the tree (WGT-020, RT-020, build log row
// 462). mt-gestures' cards have no onDismissed: after a swipe the card
// collapsed, but Flutter's Dismissible stayed mounted, and the next build
// of it (a theme, text-scale or reduce-motion change while the page was in
// the stack) failed Flutter's assertion "A dismissed Dismissible widget is
// still part of the tree" and showed a red error box. A list whose
// onDismissed removes the item gave the next item the dismissed state.

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/plux_flutter.dart';

import '../support/compile.dart';
import '../support/harness.dart';

String _uuid(int n) =>
    '01c0c462-6c00-7000-8f52-${n.toRadixString(16).padLeft(12, '0')}';

Map<String, Object?> _text(int id, Object data) => {
  'id': _uuid(id),
  'type': 'Text',
  'props': {'data': data},
};

/// A card of [label] that a swipe dismisses, with [events].
Map<String, Object?> _card(
  int id,
  Object label, {
  Map<String, Object?>? events,
}) => {
  'id': _uuid(id),
  'type': 'Dismissible',
  'props': {'resizeDuration': 100, 'movementDuration': 100},
  'events': ?events,
  'slots': {
    'child': {
      'id': _uuid(id + 1),
      'type': 'Container',
      'props': {
        'constraints': {'minHeight': 56},
      },
      'slots': {'child': _text(id + 2, label)},
    },
  },
};

Map<String, Object?> _set(String path, Object value) => {
  'steps': [
    {
      'action': 'setState',
      'id': 'set',
      'input': {'path': path, 'value': value},
    },
  ],
};

final Map<String, Object?> _swipe = {
  'id': _uuid(1),
  'key': 'swipe',
  'kind': 'page',
  'pageKind': 'screen',
  'route': 'swipe',
  'schemaVersion': '1.0.0',
  'title': 'swipe',
  'state': [
    {'id': _uuid(2), 'name': 'dismissed', 'type': 'string', 'default': 'no'},
    {
      'id': _uuid(3),
      'name': 'items',
      'type': 'list<string>',
      'default': ['one', 'two', 'three'],
    },
  ],
  'root': {
    'id': _uuid(4),
    'type': 'Scaffold',
    'slots': {
      'body': {
        'id': _uuid(5),
        'type': 'Column',
        'children': [
          _card(10, 'plain card'),
          _card(
            20,
            'handled card',
            events: {'onDismissed': _set('page.dismissed', 'yes')},
          ),
          _text(30, {r'$expr': '"dismissed: " + page.dismissed'}),
          {
            'id': _uuid(40),
            'type': 'SizedBox',
            'props': {'height': 300.0},
            'slots': {
              'child': {
                'id': _uuid(41),
                'type': 'ListView',
                'props': {
                  'items': {r'$expr': 'page.items'},
                },
                'slots': {
                  'item': _card(
                    50,
                    {r'$expr': 'item'},
                    events: {
                      'onDismissed': _set('page.items', {
                        r'$expr': 'page.items.filter(x, x != item)',
                      }),
                    },
                  ),
                },
              },
            },
          },
        ],
      },
    },
  },
};

void main() {
  late Harness h;
  setUp(() async => h = await Harness.create());
  tearDown(() => h.close());

  Future<void> start(WidgetTester tester) async {
    tester.view.physicalSize = const Size(800, 1400);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final bundles = await tester.runAsync(
      () => compileDocuments('widgets', (dir) {
        addPage(dir, 'gallery', _swipe);
      }),
    );
    await tester.runAsync(
      () => h.startFrom(bundles!['']!, {'gallery': bundles['gallery']!}),
    );
  }

  /// Shows the page; with [reduceMotion], under the platform's setting,
  /// which builds every Dismissible again.
  Future<void> show(WidgetTester tester, {bool reduceMotion = false}) async {
    await tester.pumpWidget(
      MaterialApp(
        home: Builder(
          builder: (context) => MediaQuery(
            data: MediaQuery.of(context)
                .copyWith(disableAnimations: reduceMotion),
            child: PluxScope(child: PluxView('swipe')),
          ),
        ),
      ),
    );
    await settle(tester);
  }

  Future<void> swipe(WidgetTester tester, String text) async {
    await tester.fling(find.text(text), const Offset(-700, 0), 2000);
    // The swipe, then the resize that ends with the callback.
    for (var i = 0; i < 3; i++) {
      await tester.pump(const Duration(milliseconds: 300));
    }
    await settle(tester);
  }

  testWidgets(
    'a swiped card leaves the tree with or without onDismissed, and builds '
    'again without an error [WGT-020] [RT-020] (build log row 462)',
    (tester) async {
      await start(tester);
      await show(tester);
      expect(find.byType(Dismissible), findsNWidgets(5));

      await swipe(tester, 'plain card');
      expect(tester.takeException(), isNull);
      expect(find.text('plain card'), findsNothing);

      await swipe(tester, 'handled card');
      expect(tester.takeException(), isNull);
      expect(find.text('handled card'), findsNothing);
      expect(find.text('dismissed: yes'), findsOneWidget);

      // A change that builds every Dismissible again.
      await show(tester, reduceMotion: true);
      expect(tester.takeException(), isNull);
      expect(find.byType(ErrorWidget), findsNothing);
      expect(find.text('plain card'), findsNothing);
      expect(find.text('handled card'), findsNothing);
      expect(find.byType(Dismissible), findsNWidgets(3));
      expect(
        h.errors.where((e) => e.code != PluxErrorCode.syncFailed),
        isEmpty,
      );
    },
  );

  testWidgets(
    'the item that takes a dismissed item\'s place in a list shows and can '
    'be dismissed in turn [WGT-020] (build log row 462)',
    (tester) async {
      await start(tester);
      await show(tester);
      await swipe(tester, 'one');
      expect(tester.takeException(), isNull);
      expect(find.text('one'), findsNothing);
      expect(find.text('two'), findsOneWidget);
      expect(find.text('three'), findsOneWidget);

      await swipe(tester, 'two');
      expect(tester.takeException(), isNull);
      expect(find.text('two'), findsNothing);
      expect(find.text('three'), findsOneWidget);
      expect(
        h.errors.where((e) => e.code != PluxErrorCode.syncFailed),
        isEmpty,
      );
    },
  );
}
