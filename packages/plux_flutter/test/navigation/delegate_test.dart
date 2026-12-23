// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/plux_flutter.dart';
import 'package:plux_flutter/src/actions/action_error.dart';
import 'package:plux_flutter/src/navigation/router.dart';
import 'package:plux_flutter/src/pxl/types.dart';

void main() {
  test('a page names its transition; anything else is the platform default [NAV-010]', () {
    expect(PluxTransition.parse('slideLeft'), PluxTransition.slideLeft);
    expect(PluxTransition.parse('sharedAxis'), PluxTransition.sharedAxis);
    expect(PluxTransition.parse(null), PluxTransition.platform);
    expect(PluxTransition.parse('custom'), PluxTransition.custom);
    expect(PluxTransition.parse('spin'), PluxTransition.platform);
  });

  testWidgets('each presentation shows its route type [NAV-005]', (
    tester,
  ) async {
    late BuildContext context;
    await tester.pumpWidget(
      MaterialApp(
        home: Builder(
          builder: (c) {
            context = c;
            return const SizedBox();
          },
        ),
      ),
    );
    Route<void> route(PluxPresentation p) => PluxRouteSpec(
      name: 'r',
      presentation: p,
      builder: (_) => const SizedBox(),
    ).toRoute<void>(context);
    expect(route(PluxPresentation.page), isA<PluxPageRoute<void>>());
    expect(route(PluxPresentation.dialog), isA<DialogRoute<void>>());
    expect(
      route(PluxPresentation.bottomSheet),
      isA<ModalBottomSheetRoute<void>>(),
    );
    final full = route(PluxPresentation.fullscreenDialog);
    expect(full, isA<MaterialPageRoute<void>>());
    expect((full as MaterialPageRoute<void>).fullscreenDialog, isTrue);
    expect(route(PluxPresentation.page).settings.name, 'r');
  });

  Future<void> show(
    WidgetTester tester,
    PluxTransition transition, {
    TargetPlatform platform = TargetPlatform.iOS,
  }) async {
    final nav = GlobalKey<NavigatorState>();
    await tester.pumpWidget(
      MaterialApp(
        navigatorKey: nav,
        theme: ThemeData(platform: platform),
        home: const Text('home'),
      ),
    );
    nav.currentState!.push(
      PluxPageRoute<void>(
        transition: transition,
        builder: (_) => const Text('next'),
      ),
    );
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 50));
  }

  testWidgets('each transition animates the page in its own way [NAV-010]', (
    tester,
  ) async {
    final expected = {
      PluxTransition.fade: FadeTransition,
      PluxTransition.slideLeft: SlideTransition,
      PluxTransition.slideRight: SlideTransition,
      PluxTransition.slideUp: SlideTransition,
      PluxTransition.slideDown: SlideTransition,
      PluxTransition.scale: ScaleTransition,
      PluxTransition.sharedAxis: Transform,
    };
    for (final MapEntry(key: t, value: type) in expected.entries) {
      await show(tester, t);
      final next = find.text('next');
      expect(
        find.ancestor(of: next, matching: find.byType(type)),
        findsWidgets,
        reason: t.name,
      );
    }
  });

  testWidgets('no transition shows the page at once [NAV-010]', (tester) async {
    await show(tester, PluxTransition.none);
    expect(find.text('next'), findsOneWidget);
    expect(find.text('home'), findsNothing, reason: 'the old page is covered');
    expect(find.byType(SnapshotWidget), findsNothing);
  });

  // The phone's renderer (Impeller) keeps no raster cache: every frame of a
  // transition drew both pages again in full, 6.5–18 ms of raster on the
  // mid-tier phone against its 8.3 ms frame (ADR-0119). While a page moves
  // it is drawn from a snapshot, as Flutter's zoom transition draws it.
  SnapshotController? snapshotOf(WidgetTester tester, String text) {
    final found = find.ancestor(
      of: find.text(text, skipOffstage: false),
      matching: find.byType(SnapshotWidget, skipOffstage: false),
    );
    if (found.evaluate().isEmpty) return null;
    return tester.widget<SnapshotWidget>(found.first).controller;
  }

  testWidgets(
    'a page moving in is drawn from a snapshot, and live once it stops [NAV-010] [NFR-002]',
    (tester) async {
      final cases = [
        (PluxTransition.platform, TargetPlatform.android),
        (PluxTransition.platform, TargetPlatform.iOS),
        for (final t in [
          PluxTransition.fade,
          PluxTransition.slideLeft,
          PluxTransition.slideRight,
          PluxTransition.slideUp,
          PluxTransition.slideDown,
          PluxTransition.scale,
          PluxTransition.sharedAxis,
        ])
          (t, TargetPlatform.iOS),
      ];
      for (final (t, platform) in cases) {
        final name = '${t.name} on ${platform.name}';
        await show(tester, t, platform: platform);
        expect(
          snapshotOf(tester, 'next')?.allowSnapshotting,
          isTrue,
          reason: name,
        );
        await tester.pumpAndSettle();
        expect(
          snapshotOf(tester, 'next')?.allowSnapshotting,
          isFalse,
          reason: name,
        );
      }
    },
  );

  testWidgets(
    'the page beneath is drawn from a snapshot while the next one moves over it [NAV-010] [NFR-002]',
    (tester) async {
      final nav = GlobalKey<NavigatorState>();
      await tester.pumpWidget(
        MaterialApp(navigatorKey: nav, home: const Text('home')),
      );
      PluxPageRoute<void> page(String text) => PluxPageRoute<void>(
        transition: PluxTransition.slideLeft,
        builder: (_) => Text(text),
      );
      nav.currentState!.push(page('first'));
      await tester.pumpAndSettle();
      expect(snapshotOf(tester, 'first')?.allowSnapshotting, isFalse);
      nav.currentState!.push(page('second'));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 50));
      expect(snapshotOf(tester, 'first')?.allowSnapshotting, isTrue);
      await tester.pumpAndSettle();
      expect(snapshotOf(tester, 'first')?.allowSnapshotting, isFalse);
      nav.currentState!.pop();
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 50));
      expect(snapshotOf(tester, 'first')?.allowSnapshotting, isTrue);
      expect(snapshotOf(tester, 'second')?.allowSnapshotting, isTrue);
      await tester.pumpAndSettle();
      expect(snapshotOf(tester, 'first')?.allowSnapshotting, isFalse);
    },
  );

  testWidgets('a route that allows no snapshot moves its page live [NAV-010]', (
    tester,
  ) async {
    final nav = GlobalKey<NavigatorState>();
    await tester.pumpWidget(
      MaterialApp(navigatorKey: nav, home: const Text('home')),
    );
    nav.currentState!.push(
      PluxPageRoute<void>(
        transition: PluxTransition.slideUp,
        allowSnapshotting: false,
        builder: (_) => const Text('next'),
      ),
    );
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 50));
    expect(snapshotOf(tester, 'next')?.allowSnapshotting ?? false, isFalse);
  });

  testWidgets(
    'on Android the platform default is the predictive-back transition [NAV-010]',
    (tester) async {
      await show(
        tester,
        PluxTransition.platform,
        platform: TargetPlatform.android,
      );
      expect(
        find.byWidgetPredicate(
          (w) => w.runtimeType.toString().contains('PredictiveBack'),
        ),
        findsWidgets,
      );
    },
  );

  test('a result is checked against the page\'s declared type before it crosses the navigator [NAV-003]', () {
    expect(PluxRouter.checkResult('7', 'string', const {}), '7');
    expect(
      PluxRouter.checkResult(Decimal.tryParse('12.50')!, 'decimal', const {}),
      '12.50',
    );
    expect(PluxRouter.checkResult(null, 'string', const {}), isNull);
    expect(
      () => PluxRouter.checkResult(3, 'string', const {}),
      throwsA(isA<ActionError>()),
    );
    expect(
      () => PluxRouter.checkResult(3, null, const {}),
      throwsA(isA<ActionError>()),
    );
    final item = NamedType.object('Item')
      ..fields!['title'] = const PxlType(PxlKind.string);
    expect(PluxRouter.checkResult({'title': 'a'}, 'Item', {'Item': item}), {
      'title': 'a',
    });
  });
}
