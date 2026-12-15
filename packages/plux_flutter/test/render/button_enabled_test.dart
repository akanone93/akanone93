// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

// A button's `enabled` (WGT-002, build log row 396). On ln-interests the
// SubmitBar's Done was drawn enabled with nothing picked: a button was
// drawn disabled only when it had no action, so the component kept its
// button enabled and only checked `props.enabled` when tapped. A button
// whose `enabled` is false is now drawn in Flutter's disabled style and
// runs none of its actions; bound to a condition, it follows it.

import 'package:flutter/cupertino.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/plux_flutter.dart';

import '../support/compile.dart';
import '../support/harness.dart';

String _uuid(int n) =>
    '01c0c4a6-6c00-7000-8f53-${n.toRadixString(16).padLeft(12, '0')}';

Map<String, Object?> _text(int id, Object data) => {
  'id': _uuid(id),
  'type': 'Text',
  'props': {'data': data},
};

/// Sets `page.last` to [name].
Map<String, Object?> _press(String name) => {
  'onPressed': {
    'steps': [
      {
        'action': 'setState',
        'id': 'set',
        'input': {'path': 'page.last', 'value': name},
      },
    ],
  },
};

/// A button of [type] labelled [label] in [slot], whose press records it.
Map<String, Object?> _button(
  int id,
  String type,
  String label, {
  Object? enabled,
  String slot = 'child',
}) => {
  'id': _uuid(id),
  'type': type,
  'props': {'enabled': ?enabled},
  'events': _press(label),
  'slots': {slot: _text(id + 1, label)},
};

/// Every button that takes an action, disabled; a Done button enabled once
/// something is picked; and the Pick button.
final Map<String, Object?> _buttons = {
  'id': _uuid(1),
  'key': 'buttons',
  'kind': 'page',
  'pageKind': 'screen',
  'route': 'buttons',
  'schemaVersion': '1.0.0',
  'title': 'buttons',
  'state': [
    {'id': _uuid(2), 'name': 'last', 'type': 'string', 'default': 'none'},
    {'id': _uuid(3), 'name': 'picked', 'type': 'bool', 'default': false},
  ],
  'root': {
    'id': _uuid(4),
    'type': 'Scaffold',
    'slots': {
      'body': {
        'id': _uuid(5),
        'type': 'Column',
        'children': [
          _button(10, 'FilledButton', 'filled', enabled: false),
          _button(12, 'ElevatedButton', 'elevated', enabled: false),
          _button(14, 'OutlinedButton', 'outlined', enabled: false),
          _button(16, 'TextButton', 'text', enabled: false),
          _button(18, 'IconButton', 'icon', enabled: false, slot: 'icon'),
          _button(20, 'CupertinoButton', 'cupertino', enabled: false),
          _button(22, 'FloatingActionButton', 'fab', enabled: false),
          _button(
            30,
            'FilledButton',
            'done',
            enabled: {r'$expr': 'page.picked'},
          ),
          {
            'id': _uuid(32),
            'type': 'TextButton',
            'events': {
              'onPressed': {
                'steps': [
                  {
                    'action': 'setState',
                    'id': 'set',
                    'input': {'path': 'page.picked', 'value': true},
                  },
                ],
              },
            },
            'slots': {'child': _text(33, 'pick')},
          },
          _text(40, {r'$expr': '"last: " + page.last'}),
        ],
      },
    },
  },
};

void main() {
  late Harness h;
  setUp(() async => h = await Harness.create());
  tearDown(() => h.close());

  testWidgets(
    "a button whose enabled is false is drawn in Flutter's disabled style "
    'and runs no action; bound to a condition it follows it [WGT-002] '
    '(build log row 396)',
    (tester) async {
      tester.view.physicalSize = const Size(800, 1400);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      final bundles = await tester.runAsync(
        () => compileDocuments('widgets', (dir) {
          // `enabled` is the buttons' revision 2.
          editJson('$dir/app.json', (d) => d['minRuntimeVersion'] = '0.6.0');
          addPage(dir, 'gallery', _buttons);
        }),
      );
      await tester.runAsync(
        () => h.startFrom(bundles!['']!, {'gallery': bundles['gallery']!}),
      );
      await tester.pumpWidget(
        const MaterialApp(home: PluxScope(child: PluxView('buttons'))),
      );
      await settle(tester);
      expect(tester.takeException(), isNull);

      T of<T extends Widget>(String label) => tester.widget<T>(
        find.ancestor(of: find.text(label), matching: find.byType(T)),
      );
      expect(of<FilledButton>('filled').enabled, isFalse);
      expect(of<ElevatedButton>('elevated').enabled, isFalse);
      expect(of<OutlinedButton>('outlined').enabled, isFalse);
      expect(of<TextButton>('text').enabled, isFalse);
      expect(of<IconButton>('icon').onPressed, isNull);
      expect(of<CupertinoButton>('cupertino').enabled, isFalse);
      expect(of<FloatingActionButton>('fab').onPressed, isNull);
      expect(of<FilledButton>('done').enabled, isFalse);

      // Flutter's disabled filled button: onSurface at 12 % behind the label.
      final scheme = Theme.of(tester.element(find.text('filled'))).colorScheme;
      final container = tester.widget<Material>(
        find
            .ancestor(of: find.text('filled'), matching: find.byType(Material))
            .first,
      );
      // Flutter's withOpacity(0.12) rounds to an 8-bit alpha, 31.
      expect(container.color, scheme.onSurface.withAlpha(0x1f));

      for (final label in [
        'filled',
        'elevated',
        'outlined',
        'text',
        'icon',
        'cupertino',
        'fab',
        'done',
      ]) {
        await tester.tap(find.text(label), warnIfMissed: false);
        await settle(tester);
        expect(find.text('last: none'), findsOneWidget, reason: label);
      }

      await tester.tap(find.text('pick'));
      await settle(tester);
      expect(find.text('last: none'), findsOneWidget);
      expect(of<FilledButton>('done').enabled, isTrue);
      await tester.tap(find.text('done'));
      await settle(tester);
      expect(find.text('last: done'), findsOneWidget);

      expect(tester.takeException(), isNull);
      expect(
        h.errors.where((e) => e.code != PluxErrorCode.syncFailed),
        isEmpty,
      );
    },
  );
}
