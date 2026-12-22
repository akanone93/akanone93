// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'dart:async';

import 'package:e2e_native/e2e_native.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/plux_flutter.dart';

import 'support.dart';

/// Native screens and Plux pages opening each other, and the one back stack
/// they share.
void main() {
  late Harness h;
  late NativeHost host;

  setUp(() async {
    h = await Harness.create();
    host = NativeHost();
  });
  tearDown(() => h.close());

  testWidgets(
    'a native screen opens a page by name with params and gets its result back [NAV-003]',
    (tester) async {
      await pumpNative(tester, h, host);
      await tap(tester, 'Open detail 7');
      expect(shown('Item 7'), findsOneWidget);
      await tap(tester, 'Return');
      expect(shown('Result: detail returned 7'), findsOneWidget);
      await tap(tester, 'Open confirm');
      await tap(tester, 'Yes');
      expect(shown('Result: confirm returned true'), findsOneWidget);
    },
  );

  testWidgets(
    'a page opens a native screen with params, and the screen\'s result reaches the page [NAV-002] [HST-013]',
    (tester) async {
      await pumpNative(tester, h, host);
      await tap(tester, 'Open plugin home');
      await tap(tester, 'Profile');
      expect(shown('User u-7'), findsOneWidget);
      await back(tester);
      expect(shown('Profile'), findsOneWidget);
      await tap(tester, 'Ask profile');
      expect(shown('User u-8'), findsOneWidget);
      await tap(tester, 'Confirm profile');
      await back(tester);
      expect(shown('Event: profiled {ok: true}'), findsOneWidget);
    },
  );

  testWidgets(
    'the system Back pops native screens and pages of one stack one at a time [NAV-005] [NAV-006]',
    (tester) async {
      await pumpNative(tester, h, host);
      await tap(tester, 'Open plugin home');
      await tap(tester, 'Push detail');
      await tap(tester, 'Deeper');
      expect(shown('Item 42+'), findsOneWidget);
      await back(tester);
      expect(shown('Item 42'), findsOneWidget);
      await back(tester);
      expect(shown('Push detail'), findsOneWidget);
      await tap(tester, 'Profile');
      await back(tester);
      expect(shown('Push detail'), findsOneWidget);
      await back(tester);
      expect(shown('Result: home returned null'), findsOneWidget);
    },
  );

  testWidgets(
    'popUntil returns to a page the native screen opened, and Back then leaves to the native screen [NAV-005]',
    (tester) async {
      await pumpNative(tester, h, host);
      await tap(tester, 'Open plugin home');
      await tap(tester, 'Push detail');
      await tap(tester, 'Deeper');
      await tap(tester, 'Back to home');
      expect(shown('Push detail'), findsOneWidget);
      await back(tester);
      expect(shown('Open plugin home'), findsOneWidget);
    },
  );

  testWidgets(
    'sheet and dialog pages opened over a page close on Back and leave the page [NAV-005]',
    (tester) async {
      await pumpNative(tester, h, host);
      await tap(tester, 'Open plugin home');
      await tap(tester, 'Ask');
      expect(shown('Are you sure?'), findsOneWidget);
      await back(tester);
      expect(shown('Are you sure?'), findsNothing);
      expect(shown('Push detail'), findsOneWidget);
      await tap(tester, 'Choose');
      expect(shown('Pick'), findsOneWidget);
      await back(tester);
      expect(shown('Pick'), findsNothing);
      await back(tester);
      expect(shown('Event: picked {choice: none}'), findsOneWidget);
    },
  );

  testWidgets(
    'in a tabbed shell Back pops the tab\'s own stack before the shell [NAV-005] [NAV-006]',
    (tester) async {
      await pumpNative(tester, h, host);
      await tap(tester, 'Open tabs');
      await tap(tester, 'Push detail');
      expect(shown('Item 42'), findsOneWidget);
      await back(tester);
      expect(shown('Push detail'), findsOneWidget);
      await tap(tester, 'Second tab');
      expect(shown('Second page'), findsOneWidget);
      await back(tester);
      expect(shown('Push detail'), findsOneWidget);
      await back(tester);
      expect(shown('Open tabs'), findsOneWidget);
    },
  );

  testWidgets(
    'a deep link enters on its page over the native home, and Back returns there [NAV-008]',
    (tester) async {
      await pumpNative(
        tester,
        h,
        host,
        link: Uri.parse('https://routing.plux.dev/items/42'),
      );
      expect(shown('Item 42'), findsOneWidget);
      await back(tester);
      expect(shown('Open detail 7'), findsOneWidget);
    },
  );

  testWidgets(
    'a guard applies to a deep link and to a native open alike [NAV-008] [NAV-009] [HST-010]',
    (tester) async {
      await pumpNative(
        tester,
        h,
        host,
        link: Uri.parse('plux-routing://account'),
      );
      expect(shown('Login'), findsOneWidget);
      await back(tester);
      await tap(tester, 'Sign in');
      await tap(tester, 'Open account');
      expect(shown('Account'), findsWidgets);
    },
  );

  testWidgets('a link nothing maps opens nothing and is reported [NAV-008]', (
    tester,
  ) async {
    await pumpNative(
      tester,
      h,
      host,
      link: Uri.parse('https://elsewhere.example/items/42'),
    );
    expect(shown('Open detail 7'), findsOneWidget);
    expect(
      h.errors.map((e) => e.code),
      contains(PluxErrorCode.deepLinkUnmapped),
    );
  });

  testWidgets(
    'missing or unknown names from native code never crash: an error fallback and the not-found page [NAV-007] [NAV-011]',
    (tester) async {
      await pumpNative(tester, h, host);
      final context = host.navigatorKey.currentContext!;
      unawaited(Plux.open<void>(context, 'detail'));
      await rest(tester);
      expect(shown('fallback PLX-4101'), findsOneWidget);
      await back(tester);
      unawaited(Plux.open<void>(context, 'no-such-page'));
      await rest(tester);
      expect(shown('No such page'), findsOneWidget);
      await back(tester);
      expect(shown('Open detail 7'), findsOneWidget);
    },
  );

  testWidgets(
    'a page behind a feature flag that is off shows its fallback instead [NAV-009]',
    (tester) async {
      await pumpNative(tester, h, host);
      final context = host.navigatorKey.currentContext!;
      unawaited(Plux.open<void>(context, 'beta'));
      await rest(tester);
      expect(shown('Beta'), findsNothing);
      await back(tester);
      expect(shown('Open detail 7'), findsOneWidget);
    },
  );
}
