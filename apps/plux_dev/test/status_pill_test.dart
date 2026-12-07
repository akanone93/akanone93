// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'package:flutter/material.dart';
import 'package:flutter/semantics.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_dev/dev.dart';
import 'package:plux_flutter/plux_flutter.dart';

void main() {
  testWidgets(
    '[DEV-020] the status button is its own accessible button, the size of the pill',
    (tester) async {
      final semantics = tester.ensureSemantics();
      var taps = 0;
      // Placed as the run screen places it at first: over a full-screen
      // stack, at the bottom end.
      await tester.pumpWidget(
        MaterialApp(
          home: Stack(
            children: [
              const Positioned.fill(child: ColoredBox(color: Colors.white)),
              PositionedDirectional(
                end: 12,
                bottom: 12,
                child: StatusPill(
                  key: const Key('dev-button'),
                  state: DevLinkState.live,
                  translucent: true,
                  onTap: () => taps++,
                ),
              ),
            ],
          ),
        ),
      );
      final pill = find.byKey(const Key('dev-button'));
      final node = tester.getSemantics(pill);
      // A screen reader frames the pill, not the whole screen behind it.
      expect(node.rect.size, tester.getSize(pill));
      expect(node.label, 'Connection: Live');
      expect(node.flagsCollection.isButton, isTrue);
      // And activating it does what a tap does.
      expect(node.getSemanticsData().hasAction(SemanticsAction.tap), isTrue);
      tester
          .renderObject(pill)
          .owner!
          .semanticsOwner!
          .performAction(node.id, SemanticsAction.tap);
      await tester.pump();
      expect(taps, 1);
      semantics.dispose();
    },
  );

  group(
    '[DEV-020] the floating pill over a running app (build log row 367)',
    () {
      late DevTooling tooling;
      late int searches;
      final pill = find.byKey(const Key('dev-button'));

      // A 1080 x 2340 phone with a status bar and a gesture bar, running an
      // app whose app bar has an action at its end.
      Future<void> run(WidgetTester tester) async {
        tester.view
          ..physicalSize = const Size(1080, 2340)
          ..devicePixelRatio = 2.625
          ..padding = const FakeViewPadding(top: 63, bottom: 63)
          ..viewPadding = const FakeViewPadding(top: 63, bottom: 63);
        addTearDown(tester.view.reset);
        searches = 0;
        tooling = DevTooling(
          rootKeys: const [],
          navigatorKey: GlobalKey<NavigatorState>(),
        );
        await tester.pumpWidget(
          MaterialApp(
            home: DevRunOverlay(
              tooling: tooling,
              appName: 'Shop',
              onLeave: () {},
              child: Scaffold(
                appBar: AppBar(
                  title: const Text('Shop'),
                  actions: [
                    IconButton(
                      key: const Key('app-search'),
                      icon: const Icon(Icons.search),
                      onPressed: () => searches++,
                    ),
                  ],
                ),
              ),
            ),
          ),
        );
      }

      Future<void> stop(WidgetTester tester) async {
        await tester.pumpWidget(const SizedBox());
        await tooling.dispose();
      }

      EdgeInsets padding(WidgetTester tester) =>
          MediaQuery.paddingOf(tester.element(find.byType(DevRunOverlay)));

      Rect safeArea(WidgetTester tester) => padding(
        tester,
      ).deflateRect(Offset.zero & tester.getSize(find.byType(DevRunOverlay)));

      void expectInside(Rect rect, Rect area) {
        expect(rect.left, greaterThanOrEqualTo(area.left));
        expect(rect.top, greaterThanOrEqualTo(area.top));
        expect(rect.right, lessThanOrEqualTo(area.right));
        expect(rect.bottom, lessThanOrEqualTo(area.bottom));
      }

      testWidgets(
        'sits at the bottom end of the safe area, clear of the app bar and its actions',
        (tester) async {
          await run(tester);
          final safe = safeArea(tester);
          final at = tester.getRect(pill);
          expectInside(at, safe);
          expect(at.center.dx, greaterThan(safe.center.dx));
          expect(at.center.dy, greaterThan(safe.center.dy));
          expect(at.top, greaterThan(padding(tester).top + kToolbarHeight));
          // Above where an app's bottom tab bar is, so it never covers a
          // tab (build log row 386): a Material 3 NavigationBar is 80 high.
          expect(at.bottom, lessThanOrEqualTo(safe.bottom - 80));
          // A tap on the app's own action reaches it, not the Dev sheet.
          await tester.tap(find.byKey(const Key('app-search')));
          await tester.pump();
          expect(searches, 1);
          expect(find.byKey(const Key('dev-panel')), findsNothing);
          await stop(tester);
        },
      );

      testWidgets(
        'dragged to the top start, it snaps to that corner below the app bar, never over its back button (build log row 381)',
        (tester) async {
          await run(tester);
          final safe = safeArea(tester);
          // Dropped inside the top-start quarter, away from its corner.
          final drop = safe.topLeft + Offset(safe.width / 3, safe.height / 3);
          await tester.drag(pill, drop - tester.getCenter(pill));
          await tester.pumpAndSettle();
          final at = tester.getRect(pill);
          expectInside(at, safe);
          expect(at.left, lessThanOrEqualTo(safe.left + 24));
          expect(at.overlaps(tester.getRect(find.byType(AppBar))), isFalse);
          expect(at.top, lessThanOrEqualTo(safe.top + kToolbarHeight + 24));
          // A drag is not a tap: the sheet stays closed.
          expect(find.byKey(const Key('dev-panel')), findsNothing);
          await stop(tester);
        },
      );

      testWidgets('a tap opens the Dev sheet', (tester) async {
        await run(tester);
        await tester.tap(pill);
        await tester.pump();
        expect(find.byKey(const Key('dev-panel')), findsOneWidget);
        await stop(tester);
      });
    },
  );
}
