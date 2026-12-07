// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/plux_flutter.dart';

import '../support/harness.dart';

void main() {
  final g = Harness.goldens;
  late Harness h;
  setUp(() async => h = await Harness.create());
  tearDown(() => h.close());

  // Apply Register's tab bar showed icons only, and a screen reader heard
  // "Tab 1 of 4": the labels are translations, and the shell resolved them
  // with no translation lookup (build log row 385). The features project's
  // first tab is labelled by the app's translation "Tasks".
  testWidgets(
    'a shell tab label that is a translation shows the message of the locale [NAV-005] [I18N-006] (build log row 385)',
    (tester) async {
      await tester.runAsync(
        () => h.startFrom(g.bundles['features/features.pxb']!, {
          'tasks': g.bundles['features/tasks.pxb']!,
        }),
      );
      await tester.pumpWidget(
        const MaterialApp(home: PluxScope(child: PluxShell('main'))),
      );
      await settle(tester);
      final labels = [
        for (final d in tester.widgetList<NavigationDestination>(
          find.byType(NavigationDestination),
        ))
          d.label,
      ];
      expect(labels, hasLength(2), reason: '${h.errors}');
      expect(labels.first, 'Tasks');
      expect(h.errors.where((e) => e.message.contains('shell tab')), isEmpty);
    },
  );
}
