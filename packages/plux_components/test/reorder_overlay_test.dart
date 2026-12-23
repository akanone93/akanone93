// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_components/src/scrolling.dart';

void main() {
  Widget list() => ReorderableListView(
    shrinkWrap: true,
    physics: const NeverScrollableScrollPhysics(),
    onReorderItem: (_, _) {},
    children: [
      for (final t in ['First', 'Second', 'Third'])
        ListTile(key: ValueKey(t), title: Text(t)),
    ],
  );

  testWidgets(
    'a shrink-wrapped reorderable list lays out under an unbounded axis, '
    'sized by its items [WGT-020]',
    (tester) async {
      // A page's scroll view gives its column no height limit; the list's
      // overlay could not size itself there, so the whole page failed with
      // "Overlay was given infinite constraints" (build log row 418).
      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: SingleChildScrollView(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  const Text('above'),
                  ReorderOverlayHost(child: list()),
                  const Text('below'),
                ],
              ),
            ),
          ),
        ),
      );
      expect(tester.takeException(), isNull);
      expect(find.text('Third'), findsOneWidget);
      final host = tester.getSize(find.byType(ReorderOverlayHost));
      expect(
        host.height,
        tester.getSize(find.byType(ReorderableListView)).height,
      );
      expect(host.height, lessThan(600));
      expect(
        tester.getTopLeft(find.text('below')).dy,
        greaterThanOrEqualTo(tester.getBottomLeft(find.text('Third')).dy),
      );
    },
  );

  testWidgets(
    'with a bounded height the list still fills what it is given [WGT-020]',
    (tester) async {
      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: Column(
              children: [
                SizedBox(height: 300, child: ReorderOverlayHost(child: list())),
              ],
            ),
          ),
        ),
      );
      expect(tester.takeException(), isNull);
      expect(tester.getSize(find.byType(ReorderOverlayHost)).height, 300);
    },
  );
}
