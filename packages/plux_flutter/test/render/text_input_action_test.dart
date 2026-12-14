// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

// A text field's keyboard action is one the platform offers (WGT-002,
// ADR-0031, build log row 461). On an Android phone mt-keyboards' fields
// with `continueAction`, `join`, `route` and `emergencyCall` took focus but
// opened no keyboard, and nothing reached Studio's console: Flutter's
// TextInput asserts that Android keyboards lack these four actions (and
// iOS keyboards `none` and `previous`) as the field attaches, so the
// connection never opened. The runtime passed the document's action
// straight through.

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/plux_flutter.dart';

import '../support/compile.dart';
import '../support/harness.dart';

String _uuid(int n) =>
    '01c0c461-6c00-7000-8f52-${n.toRadixString(16).padLeft(12, '0')}';

/// The actions of the page's fields, in order.
const _actions = [
  'continueAction',
  'join',
  'route',
  'emergencyCall',
  'previous',
  'done',
];

/// One field per action: each text field widget, and the rest TextFields.
Map<String, Object?> _field(int i, String action) => {
  'id': _uuid(10 + i),
  'type': switch (i) {
    1 => 'TextFormField',
    2 => 'CupertinoTextField',
    _ => 'TextField',
  },
  'props': {'textInputAction': action},
};

final Map<String, Object?> _keys = {
  'id': _uuid(1),
  'key': 'keys',
  'kind': 'page',
  'pageKind': 'screen',
  'route': 'keys',
  'schemaVersion': '1.0.0',
  'title': 'keys',
  'root': {
    'id': _uuid(2),
    'type': 'Scaffold',
    'slots': {
      'body': {
        'id': _uuid(3),
        'type': 'Column',
        'children': [for (final (i, a) in _actions.indexed) _field(i, a)],
      },
    },
  },
};

void main() {
  late Harness h;
  setUp(() async => h = await Harness.create());
  tearDown(() => h.close());

  Future<void> start(WidgetTester tester) async {
    final bundles = await tester.runAsync(
      () => compileDocuments('widgets', (dir) {
        addPage(dir, 'gallery', _keys);
      }),
    );
    await tester.runAsync(
      () => h.startFrom(bundles!['']!, {'gallery': bundles['gallery']!}),
    );
  }

  Future<void> show(WidgetTester tester) async {
    await tester.pumpWidget(
      MaterialApp(
        home: PluxScope(child: PluxView('keys', key: UniqueKey())),
      ),
    );
    await settle(tester);
  }

  List<TextInputAction?> actions(WidgetTester tester) => [
    for (final e in tester.widgetList<EditableText>(find.byType(EditableText)))
      e.textInputAction,
  ];

  List<PluxException> invalid() => [
    for (final e in h.errors)
      if (e.code == PluxErrorCode.propValueInvalid) e,
  ];

  testWidgets(
    'an action the platform does not offer leaves Flutter its default, '
    'reported once per field, so the keyboard opens [WGT-002] '
    '(build log row 461)',
    (tester) async {
      await start(tester);
      await show(tester);
      final android = defaultTargetPlatform == TargetPlatform.android;
      expect(tester.takeException(), isNull);
      expect(
        actions(tester),
        android
            ? [
                null,
                null,
                null,
                null,
                TextInputAction.previous,
                TextInputAction.done,
              ]
            : [
                TextInputAction.continueAction,
                TextInputAction.join,
                TextInputAction.route,
                TextInputAction.emergencyCall,
                null,
                TextInputAction.done,
              ],
      );
      final refused = android
          ? ['continueAction', 'join', 'route', 'emergencyCall']
          : ['previous'];
      expect(invalid(), hasLength(refused.length));
      for (final (i, name) in refused.indexed) {
        expect(invalid()[i].message, contains(name));
      }

      // The platform is sent an action it offers: Flutter's default.
      await tester.tap(find.byType(EditableText).first);
      await tester.pump();
      expect(
        tester.testTextInput.setClientArgs?['inputAction'],
        android ? 'TextInputAction.done' : 'TextInputAction.continueAction',
      );

      // Building the page again reports nothing new.
      await show(tester);
      expect(invalid(), hasLength(refused.length));
    },
    variant: const TargetPlatformVariant({
      TargetPlatform.android,
      TargetPlatform.iOS,
    }),
  );
}
