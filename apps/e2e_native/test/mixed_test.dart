// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'package:e2e_native/e2e_native.dart';
import 'package:flutter_test/flutter_test.dart';

import 'support.dart';

/// Native widgets inside pages, pages inside native screens, and the host
/// API between them.
void main() {
  late Harness h;
  late NativeHost host;

  setUp(() async {
    h = await Harness.create();
    host = NativeHost();
  });
  tearDown(() => h.close());

  testWidgets(
    'a native widget inside a page takes the page\'s props and its events reach the page\'s actions [WGT-033] [HST-021]',
    (tester) async {
      await pumpNative(tester, h, host);
      await tap(tester, 'Open slots');
      await tap(tester, 'Taps: 0');
      expect(shown('Taps: 1'), findsOneWidget);
      await back(tester);
      expect(shown('Event: tapped {count: 1}'), findsOneWidget);
    },
  );

  testWidgets(
    'a page calls a native action and uses its output [HST-031] [HST-013]',
    (tester) async {
      await pumpNative(tester, h, host);
      await tap(tester, 'Open plugin home');
      await tap(tester, 'Scan');
      expect(host.scans, ['Scan a code']);
      await back(tester);
      expect(shown('Event: scanned {code: code-1}'), findsOneWidget);
    },
  );

  testWidgets(
    'native and plugin content on one screen share an exposed entry [NAV-004] [HST-021] [STA-030]',
    (tester) async {
      await pumpNative(tester, h, host);
      await tap(tester, 'Add one');
      await tap(tester, 'Open embedded');
      expect(shown('Shared 1'), findsOneWidget);
      await tap(tester, 'Add one natively');
      expect(shown('Shared 2'), findsOneWidget);
    },
  );

  testWidgets(
    'an embedded guarded page follows the sign-in state each time the host reports a change [NAV-009] [NAV-013] [HST-010]',
    (tester) async {
      await pumpNative(tester, h, host);
      await tap(tester, 'Open embedded');
      expect(shown('Login'), findsOneWidget);
      await tap(tester, 'Sign in here');
      expect(shown('Account'), findsWidgets);
      expect(shown('Login'), findsNothing);
      await tap(tester, 'Sign out here');
      expect(shown('Login'), findsOneWidget);
      expect(shown('Account'), findsNothing);
    },
  );

  testWidgets(
    'a guarded page a native screen opens is shown only to a signed-in user [NAV-009] [HST-010]',
    (tester) async {
      await pumpNative(tester, h, host);
      await tap(tester, 'Open account');
      expect(shown('Login'), findsOneWidget);
      await back(tester);
      await tap(tester, 'Sign in');
      await tap(tester, 'Open account');
      expect(shown('Account'), findsWidgets);
      await back(tester);
      await tap(tester, 'Sign out');
      await tap(tester, 'Open account');
      expect(shown('Login'), findsOneWidget);
    },
  );
}
