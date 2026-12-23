// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'dart:io';
import 'dart:typed_data';

import 'package:e2e_native/e2e_native.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/plux_flutter.dart';

import '../../../packages/plux_flutter/test/sync/fake_server.dart';
import 'support.dart';

/// Background, resume, a killed and restarted app, and an update that
/// arrives while it runs.
void main() {
  late Harness h;
  late NativeHost host;

  setUp(() async {
    h = await Harness.create();
    host = NativeHost();
  });
  tearDown(() => h.close());

  Future<void> lifecycle(
    WidgetTester tester,
    List<AppLifecycleState> states,
  ) async {
    states.forEach(tester.binding.handleAppLifecycleStateChanged);
    await rest(tester);
  }

  testWidgets(
    'the pages and the back stack survive background and resume [NAV-005] [HST-001]',
    (tester) async {
      await pumpNative(tester, h, host);
      await tap(tester, 'Open plugin home');
      await tap(tester, 'Push detail');
      await lifecycle(tester, const [
        AppLifecycleState.inactive,
        AppLifecycleState.hidden,
        AppLifecycleState.paused,
        AppLifecycleState.hidden,
        AppLifecycleState.inactive,
        AppLifecycleState.resumed,
      ]);
      expect(shown('Item 42'), findsOneWidget);
      await back(tester);
      expect(shown('Push detail'), findsOneWidget);
    },
  );

  testWidgets(
    'a killed and restarted app keeps persisted state, not memory state, and starts at the native home [STA-003] [HST-001]',
    (tester) async {
      await pumpNative(tester, h, host);
      expect(await Plux.state<int>('visits').set(5), isTrue);
      expect(await Plux.state<int>('counter').set(3), isTrue);
      await tap(tester, 'Open detail 7');
      await lifecycle(tester, const [
        AppLifecycleState.inactive,
        AppLifecycleState.hidden,
        AppLifecycleState.paused,
      ]);
      await tester.pumpWidget(const SizedBox());
      await tester.runAsync(Plux.dispose);
      await lifecycle(tester, const [
        AppLifecycleState.hidden,
        AppLifecycleState.inactive,
        AppLifecycleState.resumed,
      ]);
      host = NativeHost();
      await pumpNative(tester, h, host);
      expect(shown('Open detail 7'), findsOneWidget);
      expect(Plux.state<int>('visits').value, 5);
      expect(Plux.state<int>('counter').value, 0);
    },
  );

  testWidgets(
    'an update synced while a page is on screen is applied once none is, and is kept after a restart [SYN-004] [SYN-005] [SYN-013]',
    (tester) async {
      final next = await tester.runAsync(
        () => compileDocuments('routing', (dir) {
          final file = File('$dir/plugins/nav/pages/second.page.json');
          file.writeAsStringSync(
            file.readAsStringSync().replaceAll('Second page', 'Newer page'),
          );
        }),
      );
      await pumpNative(tester, h, host);
      await tap(tester, 'Open second');
      expect(shown('Second page'), findsOneWidget);
      h.server.release = FakeRelease(6, next!['']!, {
        'nav': Uint8List.fromList(next['nav']!),
      });
      final result = await tester.runAsync(() async => Plux.sync());
      await rest(tester);
      expect(result!.outcome, SyncOutcome.staged);
      expect(shown('Second page'), findsOneWidget);
      final events = <SyncEvent>[];
      final listening = Plux.syncEvents.listen(events.add);
      addTearDown(listening.cancel);
      await back(tester);
      // Activation works on the sync isolate and takes as long as the disk
      // does: wait for its event, not for a time.
      while (!events.any((e) => e is SyncActivated)) {
        await settle(tester);
      }
      await rest(tester);
      expect(shown('Sync: SyncEvent.activated(6)'), findsOneWidget);
      await tap(tester, 'Open second');
      expect(shown('Newer page'), findsOneWidget);
      await tester.pumpWidget(const SizedBox());
      await tester.runAsync(Plux.dispose);
      host = NativeHost();
      await pumpNative(tester, h, host);
      await tap(tester, 'Open second');
      expect(shown('Newer page'), findsOneWidget);
    },
  );
}
