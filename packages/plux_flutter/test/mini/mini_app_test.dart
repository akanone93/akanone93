// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'dart:async';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:plux_flutter/plux_flutter.dart';
import 'package:plux_flutter/src/actions/action_error.dart';
import 'package:plux_flutter/src/control/fbs/control_controlfbs_generated.dart'
    as fbs;
import 'package:plux_flutter/src/core/app_state.dart';
import 'package:plux_flutter/src/core/runtime.dart';
import 'package:plux_flutter/src/state/providers.dart';

import 'package:plux_flutter/src/sync/sync_engine.dart';

import '../control/control_support.dart';
import '../sync/fake_device.dart';
import '../sync/fake_server.dart';

void main() {
  final goldens = Goldens.load();
  final demo = goldens.bundles['loan-calculator/demo.pxb']!;
  final loans = goldens.bundles['loan-calculator/loans.pxb']!;
  final state = goldens.bundles['state/state.pxb']!;
  final notes = goldens.bundles['state/notes.pxb']!;

  late FakePluxServer hostServer, alpha, beta;
  late ControlFixture control;
  late String dir;
  final hostKey = GlobalKey<NavigatorState>();

  setUp(() async {
    hostServer = await FakePluxServer.start();
    alpha = await FakePluxServer.start(appId: 'app_alpha');
    beta = await FakePluxServer.start(appId: 'app_beta');
    control = await ControlFixture.create();
    dir = Directory.systemTemp.createTempSync('plux_mini').path;
    hostServer.release = FakeRelease(10, demo, {'loans': loans});
    for (final s in [alpha, beta]) {
      s.release = FakeRelease(3, state, {'notes': notes});
    }
  });
  tearDown(() async {
    for (final m in PluxMiniApp.running) {
      await m.close();
    }
    await Plux.dispose();
    for (final s in [hostServer, alpha, beta]) {
      await s.close();
    }
    Directory(dir).deleteSync(recursive: true);
  });

  RuntimeOverrides overrides() => RuntimeOverrides(
    credentials: MemoryCredentialStore.new,
    configSecrets: MemorySecretStore.new,
    deviceKeys: FakeDeviceKeys.new,
    attestation: FakeAttestation.new,
    healthyAfter: const Duration(hours: 1),
  );

  PluxPublicKey targets(FakePluxServer s) => PluxPublicKey(
    keyId: s.keyId,
    algorithm: 'ed25519',
    role: 'targets',
    publicKey: s.publicKey,
  );

  Future<void> startHost() => Plux.initializeWith(
    PluxConfig(
      appId: FakePluxServer.app,
      endpoint: hostServer.endpoint,
      rootKeys: [
        targets(hostServer),
        PluxPublicKey(
          keyId: control.keyId,
          algorithm: 'ed25519',
          role: 'control',
          publicKey: control.publicKey,
        ),
      ],
      storageDirectory: dir,
      httpClient: http.Client.new,
    ),
    overrides(),
  );

  Future<PluxMiniApp> open(
    FakePluxServer s, {
    String? id,
    Map<String, PluxHostFunction> functions = const {},
  }) => PluxMiniApp.openWith(
    PluxMiniAppConfig(
      appId: id ?? s.appId,
      name: 'Mini ${s.appId}',
      endpoint: s.endpoint,
      rootKeys: [targets(s)],
      httpClient: http.Client.new,
      functions: functions,
      allows: (_, _) async => true,
      user: PluxUser(id: 'person-of-${s.appId}'),
    ),
    overrides(),
  );

  Future<void> show(WidgetTester tester, List<PluxMiniApp> apps) async {
    tester.view.physicalSize = const Size(2400, 6000);
    addTearDown(tester.view.reset);
    await tester.pumpWidget(
      MaterialApp(
        navigatorKey: hostKey,
        home: Scaffold(
          body: Column(
            children: [
              const SizedBox(height: 40, child: Text('the host')),
              for (final a in apps) Expanded(child: PluxMiniAppView(app: a)),
            ],
          ),
        ),
      ),
    );
    await tester.runAsync(
      () => Future<void>.delayed(const Duration(milliseconds: 100)),
    );
    await tester.pump();
    await tester.pump();
  }

  testWidgets('two mini apps run side by side and share neither state nor '
      'storage nor user [HST-020]', (tester) async {
    final (a, b) = (await tester.runAsync(() async {
      await startHost();
      return (await open(alpha), await open(beta));
    }))!;
    expect(a.startup.error, isNull);
    expect(b.startup.error, isNull);
    await show(tester, [a, b]);
    expect(find.textContaining('app 0'), findsNWidgets(2));

    a.container.read(appStateProvider.notifier).set('counter', 7);
    await tester.pump();
    expect(find.textContaining('app 7'), findsOneWidget);
    expect(find.textContaining('app 0'), findsOneWidget);
    expect(a.container.read(environmentProvider).user!.id, contains('alpha'));
    expect(b.container.read(environmentProvider).user!.id, contains('beta'));
    expect(Plux.container.read(environmentProvider).user, isNull);

    final folders = [
      for (final d in Directory('$dir/mini-apps').listSync())
        if (d is Directory) d.path.split('/').last,
    ];
    expect(folders, unorderedEquals(['app_alpha', 'app_beta']));
  });

  testWidgets('an identifier that is another app or a path is refused '
      '[HST-020]', (tester) async {
    await tester.runAsync(() async {
      await startHost();
      await expectLater(open(alpha, id: FakePluxServer.app), throwsStateError);
      for (final id in ['../app_fake', 'a/b', '', '.hidden']) {
        await expectLater(open(alpha, id: id), throwsArgumentError);
      }
      final a = await open(alpha);
      await expectLater(open(alpha), throwsStateError);
      await expectLater(open(alpha, id: 'APP_ALPHA'), throwsStateError);
      await a.close();
    });
  });

  testWidgets('a page of the host lies above the mini app, names it and '
      'cannot be drawn over; what the mini app opens stays in its frame '
      '[HST-020]', (tester) async {
    final a = (await tester.runAsync(() async {
      await startHost();
      return open(
        alpha,
        functions: {
          'consent': PluxHostFunction.presents(
            input: const {'type': 'object'},
            output: const {'type': 'boolean'},
            page: (call) => Scaffold(
              body: TextButton(
                onPressed: () => Navigator.pop(call.context!, true),
                child: Text('agree for ${call.miniApp}'),
              ),
            ),
          ),
        },
      );
    }))!;
    await show(tester, [a]);
    final inside = tester.element(find.textContaining('app 0'));
    expect(PluxContained.of(inside), isTrue);
    unawaited(
      showModalBottomSheet<void>(
        context: inside,
        builder: (_) => const SizedBox(height: 9000, child: Text('a sheet')),
      ),
    );
    await tester.pumpAndSettle();
    final top = tester.getTopLeft(find.byType(PluxMiniAppView)).dy;
    expect(
      tester.getTopLeft(find.text('a sheet')).dy,
      greaterThanOrEqualTo(top + kToolbarHeight),
    );

    final answer = a.callHost('consent', {});
    await tester.pumpAndSettle();
    expect(find.text('agree for app_alpha'), findsOneWidget);
    expect(find.text('Mini app_alpha'), findsOneWidget);
    expect(find.text('a sheet'), findsNothing);
    ScaffoldMessenger.of(inside)
        .showSnackBar(const SnackBar(content: Text('over it')));
    await tester.pump(const Duration(seconds: 1));
    expect(find.text('over it').hitTestable(), findsNothing);
    await tester.tap(find.text('agree for app_alpha'));
    await tester.pumpAndSettle();
    expect(await answer, isTrue);
  });

  testWidgets('the kill switch of its identifier ends a mini app, takes the '
      'page of the host with it and refuses the next start '
      '[HST-020] [SYN-060]', (tester) async {
    final a = (await tester.runAsync(() async {
      await startHost();
      return open(
        alpha,
        functions: {
          'consent': PluxHostFunction.presents(
            input: const {'type': 'object'},
            output: const {'type': 'boolean'},
            page: (_) => const Text('asks'),
          ),
        },
      );
    }))!;
    await show(tester, [a]);
    PluxMiniAppEnd? why;
    unawaited(a.ended.then((w) => why = w));
    Object? answer;
    unawaited(
      a
          .callHost('consent', {})
          .then<void>((v) => answer = v, onError: (Object e) => answer = e),
    );
    await tester.pumpAndSettle();
    expect(find.text('asks'), findsOneWidget);
    await tester.runAsync(() async {
      await serveControl(
        hostServer,
        control,
        1,
        switches: [
          fbs.KillSwitchObjectBuilder(
            scope: fbs.SwitchScope.Plugin,
            target: 'app_alpha',
          ),
        ],
      );
      await Plux.container.read(pluxRuntimeProvider)!.checkControl();
    });
    await tester.pumpAndSettle();
    expect(why, PluxMiniAppEnd.stopped);
    expect(
      answer,
      isA<ActionError>().having(
        (e) => e.kind,
        'kind',
        ActionErrorKind.cancelled,
      ),
    );
    expect(find.text('asks'), findsNothing);
    expect(find.textContaining('app 0'), findsNothing);
    expect(find.text('the host'), findsOneWidget);
    await tester.runAsync(() async {
      await Future<void>.delayed(const Duration(milliseconds: 200));
      await expectLater(open(alpha), throwsStateError);
      await PluxMiniApp.erase('app_alpha');
      expect(Directory('$dir/mini-apps/app_alpha').existsSync(), isFalse);
      // Its neighbour is not affected.
      await (await open(beta)).close();
    });
  });
}
