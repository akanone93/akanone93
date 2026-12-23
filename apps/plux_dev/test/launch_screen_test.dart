// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:go_router/go_router.dart';
import 'package:plux_dev/src/run_screen.dart';
import 'package:plux_flutter/plux_flutter.dart';

Widget _launch(
  ValueNotifier<PluxException?> refused, {
  ValueNotifier<int>? applied,
}) => MaterialApp.router(
  routerConfig: GoRouter(
    routes: [
      GoRoute(
        path: '/',
        builder: (context, _) => DevLaunchScreen(
          appName: 'Apply Register2',
          entryRoute: ValueNotifier<String?>(null),
          refused: refused,
          applied: applied,
          onLeave: () {},
        ),
      ),
    ],
  ),
);

void main() {
  // The phone refused the dev bundle (it needed pxl.format.v1, which the
  // runtime did not declare) and the screen said only "no entry screen yet"
  // after 20 seconds (build log #247, #257).
  testWidgets(
    'a refused dev bundle is said at once, with its reason [DEV-001, BND-008]',
    (tester) async {
      final refused = ValueNotifier<PluxException?>(null);
      await tester.pumpWidget(_launch(refused));
      expect(find.text('Opening Apply Register2…'), findsOneWidget);

      refused.value = PluxException(
        PluxErrorCode.unsupportedRequiredFeature,
        'the dev bundle requires pxl.format.v1',
      );
      await tester.pump();
      expect(find.text('Apply Register2 could not open'), findsOneWidget);
      expect(
        find.textContaining('the dev bundle requires pxl.format.v1'),
        findsOneWidget,
      );
      expect(find.textContaining('Update the Dev app'), findsOneWidget);
      expect(find.text('Opening Apply Register2…'), findsNothing);

      refused.value = null;
      await tester.pump();
      expect(find.text('Opening Apply Register2…'), findsOneWidget);
      await tester.pump(entryWait);
    },
  );

  // When nothing arrived the screen said "no entry screen yet" after 20
  // seconds, sending the developer to the wrong place (build log #247).
  testWidgets(
    'a long wait with no dev bundle says Studio sent nothing; one applied without an entry says so [DEV-001]',
    (tester) async {
      final applied = ValueNotifier<int>(0);
      await tester.pumpWidget(
        _launch(ValueNotifier<PluxException?>(null), applied: applied),
      );
      await tester.pump(entryWait);
      expect(
        find.text('Studio has not sent Apply Register2 yet'),
        findsOneWidget,
      );
      expect(
        find.text('Apply Register2 has no entry screen yet'),
        findsNothing,
      );

      applied.value = 1;
      await tester.pump();
      expect(
        find.text('Apply Register2 has no entry screen yet'),
        findsOneWidget,
      );
      expect(
        find.text('Studio has not sent Apply Register2 yet'),
        findsNothing,
      );
    },
  );

  // Apply Register opened at home without its tab bar, so its "See all"
  // (a switchTab to explore) was refused with PLX-4102 (build log row 383).
  testWidgets(
    'an entry route a shell tab starts at opens in that shell; another opens as a page [DEV-001] [NAV-005]',
    (tester) async {
      String? went;
      Widget launch(String entry) => MaterialApp.router(
        routerConfig: GoRouter(
          routes: [
            GoRoute(
              path: '/',
              builder: (context, _) => DevLaunchScreen(
                appName: 'Apply Register',
                entryRoute: ValueNotifier<String?>(entry),
                onLeave: () {},
                shellOf: (route) =>
                    route == 'home' ? (shell: 'main', tab: 'home') : null,
              ),
            ),
            GoRoute(
              path: '/plux-shell/:shell',
              builder: (context, state) {
                went = state.uri.toString();
                return const SizedBox();
              },
            ),
            GoRoute(
              path: '/plux/:route',
              builder: (context, state) {
                went = state.uri.toString();
                return const SizedBox();
              },
            ),
          ],
        ),
      );
      await tester.pumpWidget(launch('home'));
      await tester.pumpAndSettle();
      expect(went, '/plux-shell/main?tab=home');
      await tester.pumpWidget(launch('detail'));
      await tester.pumpAndSettle();
      expect(went, '/plux/detail');
    },
  );
}
