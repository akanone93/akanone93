// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

// Studio's open-screen replaces the screen it opened before (DEV-011, build
// log rows 431 and 448). Each open pushed the route as a deep link does, so
// after N opens N pages stayed alive, kept building and logging, and one
// secure page kept the window secure for every later one; a route a shell
// tab starts at opened outside its shell, where its switchTab failed with
// PLX-4102. A deep link and a push payload still push (NAV-008).

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/plux_flutter.dart';
import 'package:plux_flutter/src/devtools_api/dev_commands.dart';

import '../support/harness.dart';

const _ok = 'DEV_COMMAND_STATUS_OK';

void main() {
  final g = Harness.goldens;
  late Harness h;
  late GlobalKey<NavigatorState> navigator;
  late RuntimeDevCommands commands;

  setUp(() async {
    h = await Harness.create();
    navigator = GlobalKey();
  });
  tearDown(() => h.close());

  /// The routing app, entry `home`, whose shell `main` starts its tabs at
  /// `home` and `second`, under the host's [home] screen.
  Future<void> start(WidgetTester tester, Widget home) async {
    // Tall enough for the home page in the shell.
    tester.view
      ..physicalSize = const Size(800, 1600)
      ..devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.runAsync(
      () => h.startFrom(g.bundles['routing/routing.pxb']!, {
        'nav': g.bundles['routing/nav.pxb']!,
      }, navigatorKey: navigator),
    );
    commands = RuntimeDevCommands(
      runtime: h.runtime,
      container: Plux.container,
    );
    await tester.pumpWidget(
      MaterialApp(
        navigatorKey: navigator,
        home: PluxScope(child: home),
      ),
    );
    await settle(tester);
  }

  Future<void> open(
    WidgetTester tester,
    String route, [
    Map<String, String> params = const {},
  ]) async {
    final result = await tester.runAsync(
      () => commands.handle({
        'openScreen': {'route': route, 'params': params},
      }),
    );
    await settle(tester);
    await tester.pumpAndSettle();
    expect(result, {'status': _ok});
  }

  Future<void> back(WidgetTester tester) async {
    await navigator.currentState!.maybePop();
    await tester.pumpAndSettle();
  }

  Iterable<PluxErrorCode> codes() =>
      h.errors.map((e) => e.code).where((c) => c != PluxErrorCode.syncFailed);

  testWidgets(
    'two opens leave one page above the entry, and Back returns to the entry [DEV-011] (build log row 431)',
    (tester) async {
      await start(tester, const Text('host'));
      await open(tester, 'detail', {'itemId': '1'});
      await open(tester, 'count', {'n': '2'});
      expect(find.text('Count 2'), findsOneWidget);
      expect(
        find.text('Detail', skipOffstage: false),
        findsNothing,
        reason: 'the first screen is gone, not beneath',
      );
      await back(tester);
      expect(find.text('host'), findsOneWidget);
      expect(navigator.currentState!.canPop(), isFalse);
      expect(codes(), isEmpty);
    },
  );

  testWidgets(
    "a shell tab's start route opens in its shell on that tab, the shell on screen or not [DEV-011] [NAV-005] (build log row 448)",
    (tester) async {
      // The entry is the shell: the tab is selected in it.
      await start(tester, const PluxShell('main'));
      await open(tester, 'second');
      expect(find.text('Second page'), findsOneWidget);
      expect(navigator.currentState!.canPop(), isFalse, reason: 'no page');
      var shell = PluxShellScope.maybeOf(
        tester.element(find.text('Second page')),
      );
      expect(shell?.current, 1);
      // Its switchTab finds the shell.
      await tester.tap(find.text('Home tab'));
      await tester.pumpAndSettle();
      expect(find.text('Push detail'), findsOneWidget);

      // No shell on screen: the shell opens on that tab, above the entry.
      await tester.pumpWidget(const SizedBox());
      await tester.pumpWidget(
        MaterialApp(
          navigatorKey: navigator,
          home: const PluxScope(child: Text('host')),
        ),
      );
      await settle(tester);
      await open(tester, 'second');
      expect(find.text('Second page'), findsOneWidget);
      shell = PluxShellScope.maybeOf(tester.element(find.text('Second page')));
      expect(shell?.current, 1);
      // Back goes to the shell's first tab, then to the entry (row 387).
      await back(tester);
      expect(find.text('Push detail'), findsOneWidget);
      await back(tester);
      expect(find.text('host'), findsOneWidget);
      expect(
        codes(),
        isNot(contains(PluxErrorCode.navigationRefused)),
        reason: 'no switchTab failed',
      );
    },
  );

  testWidgets(
    'a deep link still pushes above the screen an open showed [NAV-008] [DEV-011] (build log row 431)',
    (tester) async {
      await start(tester, const Text('host'));
      await open(tester, 'detail', {'itemId': '1'});
      final opened = Plux.handleDeepLink(
        Uri.parse('https://routing.plux.dev/count/3'),
      );
      await settle(tester);
      await tester.pumpAndSettle();
      expect(await opened, isTrue);
      expect(find.text('Count 3'), findsOneWidget);
      await back(tester);
      expect(find.text('Detail'), findsOneWidget);
    },
  );
}
