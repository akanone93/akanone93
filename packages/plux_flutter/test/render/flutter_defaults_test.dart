// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

// A prop the document leaves unset keeps Flutter's default where Flutter's
// parameter is nullable but defaults to a value (WGT-002, ADR-0031, build
// log row 466). On the phone mt-inputs' CupertinoTextFields had no border
// or fill and a black placeholder: the generated builder passed
// `decoration: null` and `placeholderStyle: null`, which replace Flutter's
// rounded border and its placeholder grey. A TextField lost its underline
// the same way, and a CupertinoListSection its top margin.

import 'package:flutter/cupertino.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/plux_flutter.dart';

import '../support/compile.dart';
import '../support/harness.dart';

String _uuid(int n) =>
    '01c0c466-6c00-7000-8f52-${n.toRadixString(16).padLeft(12, '0')}';

Map<String, Object?> _text(int id, String data) => {
  'id': _uuid(id),
  'type': 'Text',
  'props': {'data': data},
};

final Map<String, Object?> _defaults = {
  'id': _uuid(1),
  'key': 'defaults',
  'kind': 'page',
  'pageKind': 'screen',
  'route': 'defaults',
  'schemaVersion': '1.0.0',
  'title': 'defaults',
  'root': {
    'id': _uuid(2),
    'type': 'Scaffold',
    'slots': {
      'body': {
        'id': _uuid(3),
        'type': 'Column',
        'children': [
          {
            'id': _uuid(10),
            'type': 'CupertinoTextField',
            'props': {'placeholder': 'plain'},
          },
          {
            'id': _uuid(11),
            'type': 'CupertinoTextField',
            'props': {
              'placeholder': 'styled',
              'placeholderStyle': {'color': '#FF0000FF'},
              'decoration': {'color': '#00FF00FF'},
            },
          },
          {'id': _uuid(12), 'type': 'TextField'},
          {'id': _uuid(13), 'type': 'TextFormField'},
          {
            'id': _uuid(14),
            'type': 'CupertinoListSection',
            'slots': {
              'children': [_text(15, 'row')],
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

  testWidgets(
    "an unset decoration, placeholder style or top margin keeps Flutter's "
    'default; a set one replaces it [WGT-002] (build log row 466)',
    (tester) async {
      final bundles = await tester.runAsync(
        () => compileDocuments('widgets', (dir) {
          addPage(dir, 'gallery', _defaults);
        }),
      );
      await tester.runAsync(
        () => h.startFrom(bundles!['']!, {'gallery': bundles['gallery']!}),
      );
      await tester.pumpWidget(
        MaterialApp(home: PluxScope(child: PluxView('defaults'))),
      );
      await settle(tester);
      expect(tester.takeException(), isNull);

      const cupertino = CupertinoTextField();
      final fields = tester
          .widgetList<CupertinoTextField>(find.byType(CupertinoTextField))
          .toList();
      expect(fields, hasLength(2));
      expect(fields[0].decoration, cupertino.decoration);
      expect(fields[0].placeholderStyle, cupertino.placeholderStyle);
      expect(fields[1].decoration?.color, const Color(0xFF00FF00));
      expect(fields[1].placeholderStyle?.color, const Color(0xFFFF0000));

      expect(
        tester
            .widgetList<TextField>(find.byType(TextField))
            .map((f) => f.decoration),
        everyElement(isNotNull),
      );
      expect(
        tester.widget<TextField>(find.byType(TextField).first).decoration,
        const InputDecoration(),
      );

      expect(
        tester
            .widget<CupertinoListSection>(find.byType(CupertinoListSection))
            .topMargin,
        CupertinoListSection(header: const SizedBox()).topMargin,
      );
      expect(
        h.errors.where((e) => e.code != PluxErrorCode.syncFailed),
        isEmpty,
      );
    },
  );
}
