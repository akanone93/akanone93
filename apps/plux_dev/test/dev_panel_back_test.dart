// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:go_router/go_router.dart';
import 'package:plux_dev/dev.dart';

void main() {
  late DevTooling tooling;
  late DevBackGate gate;
  late int leaves;
  late List<bool> handlesBack;

  final panel = find.byKey(const Key('dev-panel'));
  final pill = find.byKey(const Key('dev-button'));

  // The running app as the Dev app places it: the overlay is the MaterialApp's
  // `builder`, above the app's navigator, with an app route of its own.
  Future<void> run(WidgetTester tester, {double height = 800}) async {
    tester.view
      ..physicalSize = Size(400, height)
      ..devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    leaves = 0;
    handlesBack = [];
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
      SystemChannels.platform,
      (call) async {
        if (call.method == 'SystemNavigator.setFrameworkHandlesBack') {
          handlesBack.add(call.arguments as bool);
        }
        return null;
      },
    );
    addTearDown(
      () => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
        SystemChannels.platform,
        null,
      ),
    );
    // WidgetsApp ignores navigation news until the app is live.
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
    gate = DevBackGate();
    addTearDown(gate.dispose);
    tooling = DevTooling(
      rootKeys: const [],
      navigatorKey: GlobalKey<NavigatorState>(),
      deviceName: 'Pixel 8',
    );
    await tester.pumpWidget(
      MaterialApp(
        navigatorKey: tooling.navigatorKey,
        builder: (context, child) => DevRunOverlay(
          tooling: tooling,
          appName: 'Shop',
          onLeave: () => leaves++,
          backGate: gate,
          child: child!,
        ),
        home: const Scaffold(body: Text('app home')),
      ),
    );
    await tester.pump();
  }

  Future<void> stop(WidgetTester tester) async {
    await tester.pumpWidget(const SizedBox());
    await tooling.dispose();
  }

  testWidgets('[DEV-002] back closes the open panel and leaves the app alone '
      '(build log row 406)', (tester) async {
    await run(tester);
    await tester.tap(pill);
    await tester.pumpAndSettle();
    expect(panel.hitTestable(), findsOneWidget);

    await tester.binding.handlePopRoute();
    await tester.pumpAndSettle();
    expect(panel.hitTestable(), findsNothing);
    expect(find.text('app home'), findsOneWidget);
    expect(leaves, 0);

    // The panel is closed: the next back is the app's, as before.
    expect(handlesBack.last, isFalse);
    await stop(tester);
  });

  testWidgets('[DEV-002] the framework is told it handles back while the '
      'panel is open (build log row 406)', (tester) async {
    await run(tester);
    handlesBack.clear();
    await tester.tap(pill);
    await tester.pumpAndSettle();
    expect(handlesBack, isNotEmpty);
    expect(handlesBack.last, isTrue);

    await tester.tap(pill);
    await tester.pumpAndSettle();
    expect(handlesBack.last, isFalse);
    await stop(tester);
  });

  testWidgets('[DEV-002] back with a route pushed on the app closes the panel '
      'first, then pops the route (build log row 406)', (tester) async {
    await run(tester);
    tooling.navigatorKey.currentState!.push(
      MaterialPageRoute<void>(builder: (_) => const Text('pushed')),
    );
    await tester.pumpAndSettle();
    await tester.tap(pill);
    await tester.pumpAndSettle();

    await tester.binding.handlePopRoute();
    await tester.pumpAndSettle();
    expect(panel.hitTestable(), findsNothing);
    expect(find.text('pushed'), findsOneWidget);

    await tester.binding.handlePopRoute();
    await tester.pumpAndSettle();
    expect(find.text('pushed'), findsNothing);
    expect(find.text('app home'), findsOneWidget);
    await stop(tester);
  });

  testWidgets('[DEV-002] a predictive back swipe closes the panel and does '
      'not pop the pushed route (build log row 406)', (tester) async {
    await run(tester);
    tooling.navigatorKey.currentState!.push(
      MaterialPageRoute<void>(builder: (_) => const Text('pushed')),
    );
    await tester.pumpAndSettle();
    await tester.tap(pill);
    await tester.pumpAndSettle();

    Future<void> gesture(String method, [Object? args]) async {
      await tester.binding.defaultBinaryMessenger.handlePlatformMessage(
        'flutter/backgesture',
        const StandardMethodCodec().encodeMethodCall(MethodCall(method, args)),
        (_) {},
      );
      await tester.pump();
    }

    await gesture('startBackGesture', {
      'touchOffset': [5.0, 300.0],
      'progress': 0.0,
      'swipeEdge': 0,
    });
    await gesture('commitBackGesture');
    await tester.pumpAndSettle();
    expect(panel.hitTestable(), findsNothing);
    expect(find.text('pushed'), findsOneWidget);
    await stop(tester);
  });

  testWidgets('[DEV-002] on a go_router app with a shell a predictive back '
      'closes the sheet and keeps the page pushed over Home (build log row '
      '508)', (tester) async {
    tester.view
      ..physicalSize = const Size(400, 800)
      ..devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
    gate = DevBackGate();
    addTearDown(gate.dispose);
    final key = GlobalKey<NavigatorState>();
    tooling = DevTooling(
      rootKeys: const [],
      navigatorKey: key,
      deviceName: 'Pixel 8',
    );
    final router = GoRouter(
      navigatorKey: key,
      routes: [
        ShellRoute(
          builder: (_, _, child) => Scaffold(body: child),
          routes: [
            GoRoute(path: '/', builder: (_, _) => const Text('app home')),
            GoRoute(
              path: '/rl-campaign',
              builder: (_, _) => const Text('pushed'),
            ),
          ],
        ),
      ],
    );
    addTearDown(router.dispose);
    await tester.pumpWidget(
      MaterialApp.router(
        routerConfig: router,
        builder: (context, child) => DevRunOverlay(
          tooling: tooling,
          appName: 'Shop',
          onLeave: () {},
          backGate: gate,
          child: child!,
        ),
      ),
    );
    await tester.pump();
    unawaited(router.push('/rl-campaign'));
    await tester.pumpAndSettle();
    expect(find.text('pushed'), findsOneWidget);
    await tester.tap(pill);
    await tester.pumpAndSettle();
    expect(panel.hitTestable(), findsOneWidget);

    Future<void> gesture(String method, [Object? args]) async {
      await tester.binding.defaultBinaryMessenger.handlePlatformMessage(
        'flutter/backgesture',
        const StandardMethodCodec().encodeMethodCall(MethodCall(method, args)),
        (_) {},
      );
      await tester.pump();
    }

    await gesture('startBackGesture', {
      'touchOffset': [5.0, 300.0],
      'progress': 0.0,
      'swipeEdge': 0,
    });
    await gesture('commitBackGesture');
    await tester.pumpAndSettle();
    expect(panel.hitTestable(), findsNothing);
    expect(find.text('pushed'), findsOneWidget);
    await stop(tester);
  });

  testWidgets('[DEV-002] with the panel open the pill sits in the corner and '
      'the panel keeps only its room below the rows (build log row 505)', (
    tester,
  ) async {
    await run(tester);
    await tester.tap(pill);
    await tester.pumpAndSettle();
    // No app tab bar shows under the open panel, so the pill keeps no room
    // for one: it is 12 above the bottom, and the rows end just above it.
    expect(tester.getRect(pill).bottom, 800 - 12);
    final rows = tester.getRect(
      find.descendant(of: panel, matching: find.byType(Scrollable)).first,
    );
    expect(rows.bottom, greaterThanOrEqualTo(tester.getRect(pill).top - 12));

    // Closed, it is above where an app's tab bar is again (row 386).
    await tester.tap(pill);
    await tester.pumpAndSettle();
    expect(tester.getRect(pill).bottom, 800 - 80 - 12);
    await stop(tester);
  });

  testWidgets('[DEV-002] the last row of the panel scrolls clear of the '
      'status pill (build log row 405)', (tester) async {
    await run(tester, height: 700);
    await tester.tap(pill);
    await tester.pumpAndSettle();
    final scrollable = find
        .descendant(of: panel, matching: find.byType(Scrollable))
        .first;
    final position = tester.state<ScrollableState>(scrollable).position;
    position.jumpTo(position.maxScrollExtent);
    await tester.pumpAndSettle();
    final row = tester.getRect(find.text('Pixel 8'));
    expect(row.overlaps(tester.getRect(pill)), isFalse, reason: '$row');
    await stop(tester);
  });
}
