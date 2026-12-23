// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

// A page's lifecycle runs outside the build (ACT-002, build log row 450).
// onResume and onLeave reached the page in didChangeDependencies, while the
// tree was building, and ran their steps at once: a setThemeMode step there
// changed the environment, whose listeners Flutter refuses to mark for
// build mid-build ("setState() or markNeedsBuild() called during build").

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/plux_flutter.dart';
import 'package:plux_flutter/src/state/providers.dart';

import '../support/compile.dart';
import '../support/harness.dart';

String _uuid(int n) =>
    '01c0c450-6c00-7000-8f50-${n.toRadixString(16).padLeft(12, '0')}';

/// A page that counts its resumes and turns dark when it resumes, light
/// when it is left.
final Map<String, Object?> _lifecyclePage = {
  'id': _uuid(1),
  'key': 'lifecycle',
  'kind': 'page',
  'pageKind': 'screen',
  'route': 'lifecycle',
  'schemaVersion': '1.0.0',
  'title': 'lifecycle',
  'state': [
    {'id': _uuid(2), 'name': 'resumed', 'type': 'int', 'default': 0},
  ],
  'lifecycle': {
    'onLeave': {
      'steps': [
        {
          'id': 'light',
          'action': 'setThemeMode',
          'input': {'mode': 'light'},
        },
      ],
    },
    'onResume': {
      'steps': [
        {
          'id': 'dark',
          'action': 'setThemeMode',
          'input': {'mode': 'dark'},
          'next': 'count',
        },
        {
          'id': 'count',
          'action': 'setState',
          'input': {
            'path': 'page.resumed',
            'value': {r'$expr': 'page.resumed + 1'},
          },
        },
      ],
    },
  },
  'root': {
    'id': _uuid(3),
    'type': 'Scaffold',
    'slots': {
      'body': {
        'id': _uuid(4),
        'type': 'Text',
        'props': {
          'data': {r'$expr': '"resumed " + string(page.resumed)'},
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
    'a page whose onResume sets the theme mode runs it once, after the frame, and the theme applies [ACT-002] [THM-002] (build log row 450)',
    (tester) async {
      final bundles = await tester.runAsync(
        () => compileDocuments(
          'widgets',
          (dir) => addPage(dir, 'gallery', _lifecyclePage),
        ),
      );
      await tester.runAsync(
        () => h.startFrom(bundles!['']!, {
          'gallery': bundles['gallery']!,
        }, themeSource: PluxThemeSource.plux),
      );
      final navigator = GlobalKey<NavigatorState>();
      // The scope above the app, as a host app has it: the environment's
      // listeners are above the route that builds the page.
      await tester.pumpWidget(
        PluxScope(
          child: MaterialApp(
            navigatorKey: navigator,
            home: const PluxView('lifecycle'),
          ),
        ),
      );
      await settle(tester);
      Brightness brightness() =>
          Theme.of(tester.element(find.textContaining('resumed'))).brightness;
      ThemeMode mode() => Plux.container.read(environmentProvider).themeMode;

      expect(find.text('resumed 0'), findsOneWidget);
      expect(brightness(), Brightness.light);
      // Another route over the page: the page is left.
      navigator.currentState!.push(
        MaterialPageRoute<void>(builder: (_) => const Text('over')),
      );
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
      expect(mode(), ThemeMode.light);
      // Back: the page resumes, and its onResume sets the dark mode.
      navigator.currentState!.pop();
      await tester.pumpAndSettle();
      await settle(tester);
      expect(tester.takeException(), isNull);
      expect(mode(), ThemeMode.dark);
      expect(brightness(), Brightness.dark);
      // Each step ran: none failed for changing state while the tree built.
      expect(
        h.errors.where((e) => e.code != PluxErrorCode.syncFailed),
        isEmpty,
      );
      expect(find.text('resumed 1'), findsOneWidget, reason: 'once');
    },
  );
}
