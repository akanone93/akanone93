// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

// A text field bound to state keeps its caret while its own text comes back
// through the state (WGT-002, STA-010, E-A-L23). The runtime wrote the value
// into the field's controller on every key, which drops the selection: on a
// desktop the next key then replaced the whole text, and on a phone the
// caret and the keyboard's composing text were lost.

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/plux_flutter.dart';

import '../support/compile.dart';
import '../support/harness.dart';

String _uuid(int n) =>
    '01c0c4a1-2300-7000-8f52-${n.toRadixString(16).padLeft(12, '0')}';

Map<String, Object?> _field(int n, String type) => {
  'id': _uuid(n),
  'type': type,
  'props': {
    'value': {r'$expr': 'page.query'},
  },
  'events': {
    'onChanged': {
      'steps': [
        {
          'id': 'write',
          'action': 'setState',
          'input': {
            'path': 'page.query',
            'value': {r'$expr': 'event'},
          },
        },
      ],
    },
  },
};

const _types = ['TextField', 'TextFormField', 'CupertinoTextField'];

final Map<String, Object?> _page = {
  'id': _uuid(1),
  'key': 'bound',
  'kind': 'page',
  'pageKind': 'screen',
  'route': 'bound',
  'schemaVersion': '1.0.0',
  'title': 'bound',
  'state': [
    {'id': _uuid(2), 'name': 'query', 'type': 'string', 'default': ''},
  ],
  'root': {
    'id': _uuid(3),
    'type': 'Scaffold',
    'slots': {
      'body': {
        'id': _uuid(4),
        'type': 'Column',
        'children': [
          for (final (i, t) in _types.indexed) _field(10 + i, t),
          {
            'id': _uuid(20),
            'type': 'FilledButton',
            'events': {
              'onPressed': {
                'steps': [
                  {
                    'id': 'fill',
                    'action': 'setState',
                    'input': {'path': 'page.query', 'value': 'tea'},
                  },
                ],
              },
            },
            'slots': {
              'child': {
                'id': _uuid(21),
                'type': 'Text',
                'props': {'data': 'Fill'},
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

  Future<void> show(WidgetTester tester) async {
    final bundles = await tester.runAsync(
      () => compileDocuments('widgets', (dir) {
        addPage(dir, 'gallery', _page);
      }),
    );
    await tester.runAsync(
      () => h.startFrom(bundles!['']!, {'gallery': bundles['gallery']!}),
    );
    await tester.pumpWidget(
      const MaterialApp(home: PluxScope(child: PluxView('bound'))),
    );
    await settle(tester);
  }

  for (final (i, type) in _types.indexed) {
    testWidgets('$type bound to state keeps the caret and the composing text '
        'while it is typed in, and takes a value the app writes '
        '[WGT-002] [STA-010] (E-A-L23)', (tester) async {
      await show(tester);
      final field = find.byType(EditableText).at(i);
      TextEditingValue value() =>
          tester.widget<EditableText>(field).controller.value;

      await tester.showKeyboard(field);
      const typed = TextEditingValue(
        text: 'cofee',
        selection: TextSelection.collapsed(offset: 3),
        composing: TextRange(start: 0, end: 5),
      );
      tester.testTextInput.updateEditingValue(typed);
      await settle(tester);
      expect(value(), typed);
      // The other fields show what was typed.
      for (final e in tester.widgetList<EditableText>(
        find.byType(EditableText),
      )) {
        expect(e.controller.text, 'cofee');
      }

      await tester.tap(find.text('Fill'));
      await settle(tester);
      expect(value().text, 'tea');
      expect(value().selection, const TextSelection.collapsed(offset: 3));
      expect(
        h.errors.where((e) => e.code != PluxErrorCode.syncFailed),
        isEmpty,
      );
    });
  }
}
