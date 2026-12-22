// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'package:e2e_native/e2e_native.dart';
import 'package:e2e_native/plux/plux.g.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/plux_flutter.dart';

import 'support.dart';

/// The typed API `plux codegen` wrote from the app's document, and the data
/// the host wipes.
void main() {
  late Harness h;
  late NativeHost host;

  setUp(() async {
    h = await Harness.create();
    host = NativeHost();
  });
  tearDown(() => h.close());

  testWidgets(
    'generated routes, state, flags and events work against the runtime [HST-030] [HST-013] [NAV-003]',
    (tester) async {
      await pumpNative(tester, h, host);
      expect(await PluxAppState.counter.set(4), isTrue);
      expect(PluxAppState.counter.value, 4);
      expect(PluxFlags.secondLabel, 'Second');
      final picked = <String>[];
      final events = PluxHostEvents.confirmed.listen(
        (e) => picked.add('confirmed'),
      );
      addTearDown(events.cancel);
      final context = host.navigatorKey.currentContext!;
      final result = PluxScreens.detail(itemId: '9').push(context);
      await rest(tester);
      expect(shown('Item 9'), findsOneWidget);
      await tap(tester, 'Return');
      expect(await result, '9');
      await tap(tester, 'Open plugin home');
      await tap(tester, 'Ask');
      await tap(tester, 'Yes');
      expect(picked, ['confirmed']);
    },
  );

  testWidgets(
    'wiping the data on logout returns persisted and memory state to its defaults [DB-008] [HST-001]',
    (tester) async {
      await pumpNative(tester, h, host);
      expect(await PluxAppState.visits.set(5), isTrue);
      expect(await PluxAppState.counter.set(2), isTrue);
      await tester.runAsync(Plux.wipeData);
      await rest(tester);
      expect(PluxAppState.visits.value, 0);
      expect(PluxAppState.counter.value, 0);
    },
  );
}
