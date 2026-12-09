// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

// What rebuilds a page's nodes (RT-012, NFR-003). On a phone every
// keyboard frame, tab switch and push rebuilt every node of every page in
// the shell (~350 on Apply Register's home, 250–375 ms of UI thread each
// in a debug build): the page root depended on the whole MediaQuery and on
// its route's status, and made a new RenderScope on every build. Only what
// a node reads may rebuild it.

import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/plux_flutter.dart';
import 'package:plux_flutter/src/control/control_snapshot.dart';
import 'package:plux_flutter/src/control/live_control.dart';
import 'package:plux_flutter/src/data/mocks.dart';
import 'package:plux_flutter/src/experiments/control_models.dart';
import 'package:plux_flutter/src/render/renderer.dart';
import 'package:plux_flutter/src/render/scope.dart';

import '../support/harness.dart';

void main() {
  final g = Harness.goldens;
  late Harness h;
  setUp(() async => h = await Harness.create());
  tearDown(() => h.close());

  Widget app(String route) => MaterialApp(
    debugShowCheckedModeBanner: false,
    home: PluxScope(child: PluxView(route)),
  );

  Future<void> open(WidgetTester tester, String route) async {
    tester.view.physicalSize = const Size(800, 1400);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.runAsync(() async {
      await h.startFrom(g.bundles['widgets/widgets.pxb']!, {
        'gallery': g.bundles['widgets/gallery.pxb']!,
      });
      await h.loadIconFonts();
    });
    await tester.pumpWidget(app(route));
    await settle(tester);
  }

  /// Every text widget the page has built, on screen or not.
  List<Widget> texts(WidgetTester tester) => tester
      .widgetList(find.byType(RichText, skipOffstage: false))
      .toList(growable: false);

  /// How many of [before] are no longer the very widgets on screen: the
  /// nodes that built them again.
  int rebuilt(WidgetTester tester, List<Widget> before) {
    final now = texts(tester);
    expect(now, hasLength(before.length));
    var n = 0;
    for (var i = 0; i < now.length; i++) {
      if (!identical(now[i], before[i])) n++;
    }
    return n;
  }

  testWidgets(
    'the keyboard coming up and going down rebuilds no node of the page [RT-012] [NFR-003]',
    (tester) async {
      await open(tester, 'text');
      final before = texts(tester);
      expect(before, isNotEmpty);
      tester.view.viewInsets = const FakeViewPadding(bottom: 600);
      await tester.pump();
      tester.view.viewInsets = const FakeViewPadding(bottom: 300);
      await tester.pump();
      tester.view.resetViewInsets();
      await tester.pump();
      expect(rebuilt(tester, before), 0);
    },
  );

  testWidgets(
    "a page's route built again, as a shell's tab switch and a host's rebuild do, rebuilds no node [RT-012] [NFR-003]",
    (tester) async {
      await open(tester, 'text');
      final before = texts(tester);
      // A new app widget: the Navigator updates, and every route builds its
      // page again (ModalRoute.changedExternalState).
      await tester.pumpWidget(app('text'));
      await tester.pump();
      expect(rebuilt(tester, before), 0);
    },
  );

  testWidgets(
    'a route pushed over a page and popped rebuilds none of its nodes [RT-012] [NFR-003]',
    (tester) async {
      await open(tester, 'text');
      final before = texts(tester);
      final navigator = tester.state<NavigatorState>(find.byType(Navigator));
      final pushed = navigator.push(
        MaterialPageRoute<void>(builder: (_) => const Text('over')),
      );
      await tester.pumpAndSettle();
      expect(find.text('over'), findsOneWidget);
      navigator.pop();
      await pushed;
      await tester.pumpAndSettle();
      expect(rebuilt(tester, before), 0);
    },
  );

  // Flags and experiments are read when a node builds; a page that kept
  // its widget through a new control document would show the old values.
  testWidgets(
    'a new control document builds the page again, so its flags and experiments change at once [ABT-006] [RT-012]',
    (tester) async {
      await open(tester, 'text');
      final before = texts(tester);
      h.runtime.control.value = LiveControl(
        snapshot: ControlSnapshot(
          version: 2,
          expiresAt: DateTime.utc(2030),
          flags: const [
            ControlFlag(
              key: 'anything',
              type: FlagType.boolean,
              defaultValue: true,
            ),
          ],
        ),
      );
      await tester.pump();
      await tester.pump();
      expect(rebuilt(tester, before), before.length);
    },
  );

  // Each data source that loaded, refreshed or failed built the whole page
  // again: two builds of Apply Register's home (228 nodes, 14–21 ms each)
  // for one pull to refresh. A node subscribes to the sources it reads, as
  // it does to the state it reads (ADR-0119 decision 4).
  testWidgets(
    "a data source's change rebuilds only the nodes that read it [RT-012] [DAT-001] [NFR-003]",
    (tester) async {
      tester.view.physicalSize = const Size(800, 1400);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      // The data fixture is not among the harness's goldens.
      Uint8List golden(String name) =>
          File('../../schema/testdata/bundles/data/$name').readAsBytesSync();
      await tester.runAsync(
        () => h.startFrom(golden('data.pxb'), {'shop': golden('shop.pxb')}),
      );
      // Mock states, so that no source waits on a data API.
      h.runtime.dataMocks.replaceAll({
        'shop/tasks': DataMockState.error,
        'shop/count': DataMockState.loading,
        'shop/profile': DataMockState.loading,
      });
      await tester.pumpWidget(
        const MaterialApp(home: PluxScope(child: PluxView('tasks'))),
      );
      await settle(tester);
      expect(find.text('Failed'), findsOneWidget);
      Widget text(String t) => tester.widget(find.text(t));
      final count = text('Count 0');
      final me = text('Me -');
      final add = text('Add');
      h.runtime.dataMocks.select('shop/tasks', DataMockState.loading);
      await settle(tester);
      expect(find.text('Loading'), findsOneWidget, reason: 'the list read it');
      expect(identical(text('Count 0'), count), isTrue, reason: 'data.count');
      expect(identical(text('Me -'), me), isTrue, reason: 'data.profile');
      expect(identical(text('Add'), add), isTrue, reason: 'no data');
    },
  );

  // A node that rebuilt for what it reads made new widgets for its children,
  // so its whole subtree built again: on Apply Register's home a data load
  // still built 146 and 193 nodes after decision 4. A parent returns the
  // very child widgets it returned before.
  testWidgets(
    'a node that rebuilds for the state it reads does not rebuild its children [RT-012] [NFR-003]',
    (tester) async {
      await open(tester, 'animation');
      final before = tester.widget(find.text('size'));
      final scope = RenderScope.of(tester.element(find.text('size')));
      final state = Plux.container.read(
        pageStateProvider(scope.state!).notifier,
      );
      final sized = find.ancestor(
        of: find.text('size'),
        matching: find.byType(Container),
      );
      final height = tester.getSize(sized.first).height;
      state.set('on', !(state.state['on']! as bool));
      await tester.pump();
      expect(
        tester.getSize(sized.first).height,
        isNot(height),
        reason: 'the container read page.on',
      );
      expect(identical(tester.widget(find.text('size')), before), isTrue);
    },
  );

  testWidgets(
    'what the page shows still follows the window and the platform after those builds [RT-012] [WGT-010]',
    (tester) async {
      await open(tester, 'text');
      final before = texts(tester);
      // The text scale is read by every text: a change rebuilds the page.
      tester.platformDispatcher.textScaleFactorTestValue = 1.5;
      addTearDown(tester.platformDispatcher.clearTextScaleFactorTestValue);
      await tester.pump();
      expect(rebuilt(tester, before), greaterThan(0));
    },
  );

  // Apply Register's shell built its four tabs' pages in the first frames
  // (66, 94 and 51 ms of UI thread on the phone) and drew its icons only
  // after them. A tab's page builds when the tab is first shown, as
  // plux_go_router's StatefulShellRoute.indexedStack builds its branches,
  // and keeps its stack afterwards.
  testWidgets(
    "a shell builds a tab's page when the tab is first shown and keeps it [RT-011] [NAV-005] [NFR-002]",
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
      int pages() =>
          find.byType(PluxPageView, skipOffstage: false).evaluate().length;
      expect(pages(), 1, reason: 'only the first tab is shown');
      tester
          .widget<NavigationBar>(find.byType(NavigationBar))
          .onDestinationSelected!(1);
      await settle(tester);
      expect(pages(), 2);
      final second = tester.state(
        find.byType(PluxPageView, skipOffstage: false).last,
      );
      tester
          .widget<NavigationBar>(find.byType(NavigationBar))
          .onDestinationSelected!(0);
      await settle(tester);
      expect(pages(), 2, reason: 'a tab once shown keeps its stack');
      expect(
        tester.state(find.byType(PluxPageView, skipOffstage: false).last),
        same(second),
      );
    },
  );

  testWidgets(
    "switching a shell's tab rebuilds no node of the other tab's page [RT-012] [NAV-005] [NFR-003]",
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
      // The texts of the first tab's page, wherever the tab is shown.
      List<Widget> firstTab() => tester
          .widgetList(
            find.descendant(
              of: find.byType(PluxPageView, skipOffstage: false).first,
              matching: find.byType(RichText, skipOffstage: false),
            ),
          )
          .toList(growable: false);
      Future<void> select(int tab) async {
        tester
            .widget<NavigationBar>(find.byType(NavigationBar))
            .onDestinationSelected!(tab);
        await settle(tester);
      }

      expect(
        tester.widget<NavigationBar>(find.byType(NavigationBar)).destinations,
        hasLength(2),
        reason: '${h.errors}',
      );
      // The second tab is built the first time it is shown; what its page
      // loads then may change what the first tab's page reads.
      await select(1);
      await select(0);
      final before = firstTab();
      expect(before, isNotEmpty);
      await select(1);
      // Back to the first tab: its page is the one built before.
      await select(0);
      final after = firstTab();
      expect(after, hasLength(before.length));
      var changed = 0;
      for (var i = 0; i < before.length; i++) {
        if (!identical(after[i], before[i])) changed++;
      }
      expect(changed, 0);
    },
  );
}
