// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/plux_flutter.dart';
import 'package:plux_flutter/src/l10n/locale_controller.dart';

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

  // In Arabic Apply Register's pages turned right-to-left but the tab bar
  // kept its left-to-right order: the shell is built outside every page,
  // and only pages took the direction of the locale Plux was given (build
  // log row 388). The fixtures with a shell have no Arabic, so the test
  // gives the app English under a right-to-left host.
  testWidgets(
    "a shell's tab bar reads in the direction of the locale Plux was given, as pages do [I18N-004] (build log row 388)",
    (tester) async {
      await tester.runAsync(
        () => h.startFrom(g.bundles['features/features.pxb']!, {
          'tasks': g.bundles['features/tasks.pxb']!,
        }),
      );
      await tester.pumpWidget(
        MaterialApp(
          builder: (_, child) =>
              Directionality(textDirection: TextDirection.rtl, child: child!),
          home: const PluxScope(child: PluxShell('main')),
        ),
      );
      await settle(tester);
      await tester.runAsync(() async {
        Plux.setLocale(const Locale('en'));
        await Plux.container.read(localeControllerProvider.notifier).settled();
      });
      await settle(tester);
      expect(
        Directionality.of(tester.element(find.byType(NavigationBar))),
        TextDirection.ltr,
      );
    },
  );

  // Apply Register's tab bar was light, in the Dev app's theme, under the
  // app's dark pages: only pages resolved the app's theme (build log row
  // 384). The features theme's color.primary is #5B3DF5; the Dev app
  // builds its themes from the Plux tokens alone.
  testWidgets(
    "a shell's tab bar takes the app's theme, not the host's [THM-002] (build log row 384)",
    (tester) async {
      await tester.runAsync(
        () => h.startFrom(g.bundles['features/features.pxb']!, {
          'tasks': g.bundles['features/tasks.pxb']!,
        }, themeSource: PluxThemeSource.plux),
      );
      await tester.pumpWidget(
        MaterialApp(
          theme: ThemeData(
            colorScheme: ColorScheme.fromSeed(
              seedColor: const Color(0xFF00A000),
            ),
          ),
          home: const PluxScope(child: PluxShell('main')),
        ),
      );
      await settle(tester);
      final bar = tester.element(find.byType(NavigationBar));
      expect(Theme.of(bar).colorScheme.primary, const Color(0xFF5B3DF5));
    },
  );
}
