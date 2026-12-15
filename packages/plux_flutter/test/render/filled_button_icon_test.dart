// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

// A FilledButton's icon slot (WGT-002, build log row 473). mt-buttons'
// "end" button looked like its "start" one: the star was the first child
// of the label's Row, and a ButtonStyle's `iconAlignment` moves only the
// icon of Flutter's `FilledButton.icon`. A FilledButton whose `icon` slot
// is filled is now built by `FilledButton.icon`, with its child as the
// label, so the style's `iconAlignment` puts the icon at the start or the
// end; without the slot the button is built as before.

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/plux_flutter.dart';

import '../support/compile.dart';
import '../support/harness.dart';

String _uuid(int n) =>
    '01c0c4d9-6c00-7000-8f53-${n.toRadixString(16).padLeft(12, '0')}';

Map<String, Object?> _text(int id, String data) => {
  'id': _uuid(id),
  'type': 'Text',
  'props': {'data': data},
};

/// A filled button labelled `label <name>`, with the icon `icon <name>`
/// when [icon], placed by [alignment] when set.
Map<String, Object?> _button(
  int id,
  String name, {
  bool icon = true,
  String? alignment,
}) => {
  'id': _uuid(id),
  'type': 'FilledButton',
  'props': {
    if (alignment != null) 'style': {'iconAlignment': alignment},
  },
  'events': {
    'onPressed': {
      'steps': [
        {'id': 'done', 'action': 'pop'},
      ],
    },
  },
  'slots': {
    'child': _text(id + 1, 'label $name'),
    if (icon) 'icon': _text(id + 2, 'icon $name'),
  },
};

final Map<String, Object?> _buttons = {
  'id': _uuid(1),
  'key': 'buttons',
  'kind': 'page',
  'pageKind': 'screen',
  'route': 'buttons',
  'schemaVersion': '1.0.0',
  'title': 'buttons',
  'root': {
    'id': _uuid(2),
    'type': 'Scaffold',
    'slots': {
      'body': {
        'id': _uuid(3),
        'type': 'Column',
        'props': {'crossAxisAlignment': 'start'},
        'children': [
          _button(10, 'default'),
          _button(20, 'start', alignment: 'start'),
          _button(30, 'end', alignment: 'end'),
          _button(40, 'plain', icon: false),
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
    "a FilledButton's icon slot builds FilledButton.icon, whose icon the "
    "style's iconAlignment puts at the start or the end [WGT-002] (build log "
    'row 473)',
    (tester) async {
      final bundles = await tester.runAsync(
        () => compileDocuments('widgets', (dir) {
          // The icon slot is FilledButton's revision 2.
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

      double x(String text) => tester.getTopLeft(find.text(text)).dx;
      Rect button(String name) => tester.getRect(
        find.ancestor(
          of: find.text('label $name'),
          matching: find.byType(FilledButton),
        ),
      );

      // The icon leads by default and with start, 8 dp before the label,
      // inside the icon button's padding of 16 and 24.
      for (final name in ['default', 'start']) {
        final b = button(name);
        expect(x('icon $name'), b.left + 16, reason: name);
        expect(x('label $name'), greaterThan(x('icon $name')), reason: name);
      }
      final end = button('end');
      expect(x('label end'), end.left + 16);
      expect(x('icon end'), greaterThan(x('label end')));
      // The padding stays 16 at the start and 24 at the end either way
      // (Flutter's EdgeInsetsDirectional.fromSTEB(16, 0, 24, 0)).
      expect(
        tester.getTopRight(find.text('icon end')).dx,
        moreOrLessEquals(end.right - 24),
      );
      expect(
        tester.getTopRight(find.text('label start')).dx,
        moreOrLessEquals(button('start').right - 24),
      );

      // Without an icon the label sits in the plain button's padding of 24.
      expect(x('label plain'), button('plain').left + 24);
      expect(
        h.errors.where((e) => e.code != PluxErrorCode.syncFailed),
        isEmpty,
      );
    },
  );
}
