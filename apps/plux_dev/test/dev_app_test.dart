// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:isolate';

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_dev/dev.dart';
import 'package:plux_devtools/plux_devtools.dart';
import 'package:plux_flutter/plux_flutter.dart';

/// Whether [http] and [socket] can be sent to and called on another isolate,
/// as the runtime's sync and data workers do. A top-level function, so that
/// the closure it sends captures nothing else.
Future<bool> _crossIsolates(
  Object? Function() http,
  HttpClient Function() socket,
) => Isolate.run(() {
  http();
  socket().close(force: true);
  return true;
});

/// The development key a join certifies for app_1 (ADR-0109).
final PluxPublicKey _devKey = PluxPublicKey(
  keyId: 'k-dev',
  algorithm: 'ed25519',
  role: 'targets',
  publicKey: Uint8List(32),
);

const _link =
    'plux-dev://pair?server=https%3A%2F%2Fplux.example.org&token=a.e30.c';

/// A signed-in phone with canned answers that records its calls.
final class FakePhone implements SignedInPhone {
  FakePhone({
    this.list = const [
      DevPhoneApp(id: 'app_1', name: 'Shop', live: true),
      DevPhoneApp(id: 'app_2', name: 'Bank', live: false),
    ],
    this.needsNumber = true,
  });

  List<DevPhoneApp> list;
  bool needsNumber;
  DateTime? joinExpiresAt;
  DevPhoneException? joinError;
  DevPhoneException? appsError;
  final List<String> calls = [];

  @override
  final DevPhoneAccount account = DevPhoneAccount(
    server: Uri.parse('https://plux.example.org'),
    phoneId: 'p1',
    userDisplay: 'Ada',
    organizationName: 'Acme',
  );

  @override
  Future<List<DevPhoneApp>> apps() async {
    calls.add('apps');
    if (appsError case final e?) throw e;
    return list;
  }

  @override
  Future<DevJoin> requestJoin(String appId) async {
    calls.add('join:$appId');
    if (joinError case final e?) throw e;
    return DevJoin(
      requestId: needsNumber ? 'r1' : '',
      sessionId: 's1',
      environment: 'development',
      options: needsNumber ? const [12, 42, 77] : const [],
      expiresAt: joinExpiresAt,
      appId: appId,
      pairingLink: needsNumber ? null : _link,
      developmentKey: needsNumber ? null : _devKey,
    );
  }

  @override
  Future<DevJoined> completeJoin(DevJoin join, int number) async {
    if (!join.needsNumber) {
      trusted.add(join.appId);
      return DevJoined(pairingLink: _link, developmentKey: _devKey);
    }
    calls.add('pick:$number');
    if (number != 42) {
      throw const DevPhoneException(DevPhoneFailure.wrongNumber, 'PLX-9210');
    }
    trusted.add(join.appId);
    return DevJoined(pairingLink: _link, developmentKey: _devKey);
  }

  /// The apps whose key a join certified.
  final Set<String> trusted = {};

  @override
  Future<PluxPublicKey?> trustedKeyOf(String appId) async =>
      trusted.contains(appId) ? _devKey : null;

  @override
  Future<void> signOut() async => calls.add('signOut');
}

final class FakeClaim implements PhoneSignIn {
  FakeClaim(this.phone);

  final FakePhone phone;
  int? picked;

  @override
  List<int> get options => const [12, 42, 77];

  @override
  DateTime? get expiresAt => null;

  @override
  String get userDisplay => 'Ada';

  @override
  String get organizationName => 'Acme';

  @override
  Future<SignedInPhone> complete(int number) async {
    picked = number;
    if (number != 42) {
      throw const DevPhoneException(DevPhoneFailure.wrongNumber, 'PLX-9210');
    }
    return phone;
  }
}

final class FakeDirectory implements PhoneDirectory {
  FakeDirectory({this.stored, this.claimed, this.claimError});

  SignedInPhone? stored;
  FakeClaim? claimed;

  /// What claiming throws, as the server's refusal would.
  final DevPhoneException? claimError;
  final List<String> links = [];

  @override
  Future<SignedInPhone?> restore() async => stored;

  @override
  Future<PhoneSignIn> claim(DevSignInLink link) async {
    links.add(link.grant);
    if (claimError case final e?) throw e;
    return claimed!;
  }
}

final class _Diagnostics implements PluxDiagnostics {
  @override
  final ValueNotifier<List<PluxDiagnostic>> log = ValueNotifier([
    PluxDiagnostic(
      at: DateTime(2026, 11, 12, 9, 30),
      error: const PluxException(
        PluxErrorCode.stateWriteTypeMismatch,
        'bad value',
      ),
    ),
  ]);
  @override
  final ValueNotifier<PluxReleaseInfo?> release = ValueNotifier(
    const PluxReleaseInfo(sequence: 7, plugins: []),
  );
  @override
  final ValueNotifier<SyncEvent?> syncStatus = ValueNotifier(
    const SyncActivated(7),
  );
  @override
  final ValueNotifier<List<PluxActionTrace>> actionTraces = ValueNotifier(
    const [],
  );
}

/// The Dev app's flow (DEV-001, DEV-002, ADR-0104).
void main() {
  final paired = <String>[];
  final ended = <String>[];

  /// What the phone keeps (ADR-0118), what opening a kept app was given and
  /// answered, and what was forgotten (null: every app).
  var kept = <PluxKeptDevApp>[];
  final opened = <List<PluxPublicKey>>[];
  Object? openAnswer;
  final forgotten = <String?>[];
  final steps = <String>[];

  /// Holds a pairing until completed, and what it then throws (ADR-0119).
  Completer<void>? pairGate;
  Error? pairFailure;

  PluxDevSession fakeSession() => PluxDevSession(
    devRootKeys: const [],
    extensions: <String, DevCommandHandler>{},
    isAvailable: true,
    pairer: (link, {required devRootKeys, required extensions}) async {
      paired.add(link);
      steps.add('pair');
      await pairGate?.future;
      if (pairFailure case final Error failure) throw failure;
      return (
        sessionId: 's1',
        deviceId: 'd1',
        close: () async => ended.add(link),
      );
    },
  );

  setUp(() {
    paired.clear();
    ended.clear();
    kept = [];
    opened.clear();
    openAnswer = null;
    forgotten.clear();
    steps.clear();
    pairGate = null;
    pairFailure = null;
  });

  Widget app({
    required PhoneDirectory phones,
    Future<Object?> Function(PluxConfig config)? start,
    Future<void> Function()? stop,
    Future<String?> Function(NavigatorState navigator)? scan,
    ValueListenable<String?>? entry,
    PluxDiagnostics Function()? diagnostics,
    void Function(PluxAuthDelegate? delegate)? setAuthDelegate,
    bool debugBuild = true,
  }) => DevApp(
    phones: phones,
    deviceName: 'Pixel 8',
    setAuthDelegate: setAuthDelegate ?? (_) {},
    debugBuild: debugBuild,
    startRuntime: start ?? (_) async => null,
    stopRuntime: stop ?? () async {},
    scope: (child) => child,
    entryRoute: () => entry ?? ValueNotifier<String?>(null),
    scan:
        scan ??
        (_) async =>
            'plux-dev://signin?server=https%3A%2F%2Fplux.example.org&grant=g1'
            '&root=AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA',
    newSession: fakeSession,
    diagnostics: diagnostics ?? _Diagnostics.new,
    keptApps: () async => kept,
    openKept: (keys) async {
      opened.add(keys);
      steps.add('openKept');
      return switch (openAnswer) {
        final PluxKeptDevApp k => k,
        final Exception e => throw e,
        _ => null,
      };
    },
    forgetApps: ({appId}) async {
      forgotten.add(appId);
      kept = [
        if (appId != null)
          for (final k in kept)
            if (k.appId != appId) k,
      ];
    },
  );

  final bank = PluxKeptDevApp(
    appId: 'app_2',
    environment: 'development',
    channel: 'main',
    name: 'Bank',
    sequence: 4,
    updatedAt: DateTime(2026, 12, 8, 14, 5),
  );

  Future<void> settle(WidgetTester tester) async {
    for (var i = 0; i < 6; i++) {
      await tester.pump(const Duration(milliseconds: 50));
    }
  }

  testWidgets(
    '[DEV-003] a scanned code opens only an app whose key a join certified',
    (tester) async {
      final phone = FakePhone();
      PluxConfig? started;
      // A session's pairing code whose token names app_1.
      final payload = base64Url
          .encode(utf8.encode(jsonEncode({'app': 'app_1'})))
          .replaceAll('=', '');
      final code =
          'plux-dev://pair?server=https%3A%2F%2Fplux.example.org&token=a.$payload.c';
      await tester.pumpWidget(
        app(
          phones: FakeDirectory(stored: phone),
          scan: (_) async => code,
          start: (config) async {
            started = config;
            return null;
          },
        ),
      );
      await settle(tester);
      await tester.tap(find.byKey(const Key('scan')));
      await settle(tester);
      // Never opened from the list, so no key is trusted for it: refused.
      expect(started, isNull);
      expect(find.textContaining('Open Shop from the list once'), findsOne);
      expect(paired, isEmpty);
      // Once a join certified its key, the same code opens it with that key.
      phone.trusted.add('app_1');
      await tester.tap(find.byKey(const Key('scan')));
      await settle(tester);
      expect(started?.rootKeys, [_devKey]);
      expect(paired, [code]);
    },
  );

  testWidgets(
    '[DEV-002] connecting: scan Studio\'s code, pick its number, see the apps',
    (tester) async {
      final phone = FakePhone();
      final claim = FakeClaim(phone);
      final phones = FakeDirectory(claimed: claim);
      await tester.pumpWidget(app(phones: phones));
      await settle(tester);
      expect(find.text('Plux Dev'), findsWidgets);
      await tester.tap(find.byKey(const Key('scan')));
      await settle(tester);
      expect(phones.links, ['g1']);
      expect(find.text('Pick the number shown in Studio'), findsOneWidget);
      expect(find.textContaining('Ada · Acme'), findsOneWidget);
      await tester.tap(find.byKey(const Key('number-42')));
      await settle(tester);
      expect(claim.picked, 42);
      expect(find.text('Your apps'), findsWidgets);
      expect(find.text('Shop'), findsOneWidget);
      expect(find.text('Open in Studio'), findsOneWidget);
      expect(find.text('Not open in Studio'), findsOneWidget);
    },
  );

  testWidgets(
    '[DEV-002] a wrong number does not connect, and says what to do',
    (tester) async {
      final phones = FakeDirectory(claimed: FakeClaim(FakePhone()));
      await tester.pumpWidget(app(phones: phones));
      await settle(tester);
      await tester.tap(find.byKey(const Key('scan')));
      await settle(tester);
      await tester.tap(find.byKey(const Key('number-12')));
      await settle(tester);
      expect(
        find.textContaining("That wasn't the number Studio showed"),
        findsOneWidget,
      );
      expect(find.text('Your apps'), findsNothing);
    },
  );

  test('[DEV-002] a session that refuses the phone says why in words, not a Dart error (build log row 380)', () {
    final unavailable = sessionRefusal('PLX-6009');
    expect(unavailable, contains('device check could not be completed'));
    expect(unavailable, contains('Sign out'));
    expect(unavailable, isNot(contains('Bad state')));
    expect(sessionRefusal('PLX-6010'), contains('clock'));
    expect(
      sessionRefusal('PLX-9205'),
      'The session refused this phone (PLX-9205).',
    );
  });

  testWidgets(
    '[DEV-002] the connect screen connects by scanning only: no link to paste (the maintainer, 2026-12-07)',
    (tester) async {
      await tester.pumpWidget(app(phones: FakeDirectory()));
      await settle(tester);
      expect(find.byKey(const Key('scan')), findsOneWidget);
      expect(find.byKey(const Key('paste')), findsNothing);
      expect(find.textContaining('Paste'), findsNothing);
    },
  );

  testWidgets(
    '[DEV-002] connecting with a scanned code: pick the number, see the apps',
    (tester) async {
      final phone = FakePhone();
      final claim = FakeClaim(phone);
      final phones = FakeDirectory(claimed: claim);
      await tester.pumpWidget(
        app(
          phones: phones,
          scan: (_) async =>
              'plux-dev://signin?server=https%3A%2F%2Fplux.example.org&grant=g1'
              '&root=AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA',
        ),
      );
      await settle(tester);
      await tester.tap(find.byKey(const Key('scan')));
      await settle(tester);
      expect(tester.takeException(), isNull);
      expect(phones.links, ['g1']);
      await tester.tap(find.byKey(const Key('number-42')));
      await settle(tester);
      expect(claim.picked, 42);
      expect(find.text('Your apps'), findsWidgets);
    },
  );

  testWidgets(
    '[DEV-002] a refused DPoP proof says to check the clocks, not that the phone was signed out (build log row 377)',
    (tester) async {
      final phones = FakeDirectory(
        claimError: const DevPhoneException(
          DevPhoneFailure.proofRefused,
          'PLX-6010: dpop proof failed check "iat"',
        ),
      );
      await tester.pumpWidget(
        app(
          phones: phones,
          scan: (_) async =>
              'plux-dev://signin?server=https%3A%2F%2Fplux.example.org&grant=g1'
              '&root=AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA',
        ),
      );
      await settle(tester);
      await tester.tap(find.byKey(const Key('scan')));
      await settle(tester);
      expect(find.textContaining('clock'), findsOneWidget);
      expect(find.textContaining('signed out'), findsNothing);
    },
  );

  testWidgets('[DEV-002] a code that is not a sign-in code is refused', (
    tester,
  ) async {
    final phones = FakeDirectory();
    await tester.pumpWidget(app(phones: phones, scan: (_) async => _link));
    await settle(tester);
    await tester.tap(find.byKey(const Key('scan')));
    await settle(tester);
    expect(phones.links, isEmpty);
    expect(find.textContaining("isn't a Plux Dev code"), findsOneWidget);
  });

  testWidgets('[DEV-001] a join whose number was not picked in time says so', (
    tester,
  ) async {
    // Already past its expiry: the picker closes on its first tick, as it
    // does when nobody picks in time (build log row 355).
    final phone = FakePhone()..joinExpiresAt = DateTime.now();
    await tester.pumpWidget(app(phones: FakeDirectory(stored: phone)));
    await settle(tester);
    await tester.tap(find.text('Shop'));
    await settle(tester);
    expect(find.text('Pick the number shown in Studio'), findsOneWidget);
    await tester.pump(const Duration(seconds: 1));
    await settle(tester);
    expect(find.text('Pick the number shown in Studio'), findsNothing);
    expect(
      find.text(
        'The request expired before a number was picked. Tap Shop to try again.',
      ),
      findsOneWidget,
    );
    expect(phone.calls, isNot(contains(startsWith('pick:'))));
  });

  testWidgets(
    '[DEV-001] tapping an app joins with the number and opens it, with the dev button',
    (tester) async {
      final phone = FakePhone();
      PluxConfig? started;
      await tester.pumpWidget(
        app(
          phones: FakeDirectory(stored: phone),
          start: (config) async {
            started = config;
            return null;
          },
        ),
      );
      await settle(tester);
      await tester.tap(find.text('Shop'));
      await settle(tester);
      expect(find.text('Pick the number shown in Studio'), findsOneWidget);
      await tester.tap(find.byKey(const Key('number-42')));
      await settle(tester);
      expect(phone.calls, containsAllInOrder(['join:app_1', 'pick:42']));
      expect(started!.appId, 'app_1');
      // The app's certified development key, and no other (ADR-0109).
      expect(started!.rootKeys, [_devKey]);
      expect(started!.environment, 'development');
      expect(
        started!.endpoint.toString(),
        startsWith('https://plux.example.org'),
      );
      expect(paired, [_link]);
      // No page between the tap and the app: it opens at its entry screen as
      // soon as the release names one.
      expect(find.text('Opening Shop…'), findsOneWidget);
      expect(find.byKey(const Key('dev-button')), findsOneWidget);
      // A screen reader frames the dev button itself, not the whole screen
      // its label would otherwise merge into (build log row 353).
      final dev = tester.getSemantics(find.byKey(const Key('dev-button')));
      expect(dev.label, startsWith('Connection: '));
      expect(
        dev.rect.size,
        tester.getSize(find.byKey(const Key('dev-button'))),
      );
      // The runtime starts its sync worker with these on another isolate: a
      // factory that closes over the app's state fails there.
      final http = started!.httpClient!;
      final socket = started!.webSocketClient!;
      expect(await tester.runAsync(() => _crossIsolates(http, socket)), isTrue);

      // One sheet holds the actions and the diagnostics, in tabs: no second
      // panel over the app.
      await tester.tap(find.byKey(const Key('dev-button')));
      await settle(tester);
      expect(find.byKey(const Key('reconnect')), findsOneWidget);
      expect(find.byKey(const Key('tab-connection')), findsOneWidget);
      await tester.tap(find.byKey(const Key('tab-problems')));
      await settle(tester);
      expect(find.text('PLX-5301'), findsOneWidget);
      expect(find.text('bad value'), findsOneWidget);
      await tester.tap(find.byKey(const Key('tab-sync')));
      await settle(tester);
      expect(find.text('release 7 active'), findsOneWidget);
      await tester.tap(find.byKey(const Key('leave')));
      await settle(tester);
      expect(ended, [_link]);
      expect(find.text('Your apps'), findsWidgets);
    },
  );

  testWidgets(
    '[A11Y-001] a screen reader reads the open Dev sheet, and not the app beneath it (build log row 389)',
    (tester) async {
      final semantics = tester.ensureSemantics();
      await tester.pumpWidget(
        app(
          phones: FakeDirectory(stored: FakePhone()),
          start: (_) async => null,
        ),
      );
      await settle(tester);
      await tester.tap(find.text('Shop'));
      await settle(tester);
      await tester.tap(find.byKey(const Key('number-42')));
      await settle(tester);
      // What a screen reader moves through, in its order.
      List<String> read() => [
        for (final n in tester.semantics.simulatedAccessibilityTraversal())
          n.label,
      ];
      expect(read(), contains('Opening Shop…'));
      await tester.tap(find.byKey(const Key('dev-button')));
      await settle(tester);
      final sheet = read();
      expect(sheet, contains('Shop'));
      expect(sheet, contains('Leave'));
      expect(sheet, contains(matches('Reconnect|Join again')));
      expect(
        sheet,
        isNot(contains('Opening Shop…')),
        reason: 'the sheet is modal: the app beneath is not read',
      );
      semantics.dispose();
    },
  );

  testWidgets(
    '[DEV-002] a phone out of the session joins again from the sheet, with the number Studio shows',
    (tester) async {
      final phone = FakePhone();
      var starts = 0;
      await tester.pumpWidget(
        app(
          phones: FakeDirectory(stored: phone),
          start: (_) async {
            starts++;
            return null;
          },
        ),
      );
      await settle(tester);
      await tester.tap(find.text('Shop'));
      await settle(tester);
      await tester.tap(find.byKey(const Key('number-42')));
      await settle(tester);
      expect(paired, [_link]);

      // The link is over (Offline): the sheet offers to join again, and the
      // number picker comes up by itself when Studio asks for one.
      await tester.tap(find.byKey(const Key('dev-button')));
      await settle(tester);
      expect(find.text('Join again'), findsOneWidget);
      await tester.tap(find.byKey(const Key('reconnect')));
      await settle(tester);
      expect(find.text('Pick the number shown in Studio'), findsOneWidget);
      await tester.tap(find.byKey(const Key('number-42')));
      await settle(tester);
      expect(phone.calls.where((c) => c == 'join:app_1'), hasLength(2));
      // The old pairing ends and a new one starts; the app keeps running.
      expect(ended, [_link]);
      expect(paired, [_link, _link]);
      expect(starts, 1);
    },
  );

  testWidgets(
    '[DEV-002] the debug panel opens in place over the app, resizes by its handle and closes beside it',
    (tester) async {
      final phone = FakePhone();
      await tester.pumpWidget(app(phones: FakeDirectory(stored: phone)));
      await settle(tester);
      await tester.tap(find.text('Shop'));
      await settle(tester);
      await tester.tap(find.byKey(const Key('number-42')));
      await settle(tester);

      await tester.tap(find.byKey(const Key('dev-button')));
      await settle(tester);
      // No route on the running app's navigator: the panel is an overlay.
      expect(find.byType(BottomSheet), findsNothing);
      final panel = find.byKey(const Key('dev-panel'));
      expect(panel, findsOneWidget);
      final before = tester.getSize(panel).height;
      await tester.drag(
        find.byKey(const Key('dev-panel-handle')),
        const Offset(0, -120),
      );
      await settle(tester);
      expect(tester.getSize(panel).height, greaterThan(before));

      await tester.tapAt(const Offset(20, 60));
      await settle(tester);
      expect(find.byKey(const Key('dev-scrim')), findsNothing);
      expect(find.byKey(const Key('dev-panel')).hitTestable(), findsNothing);
      // It opens again at once: it is kept, not built again.
      await tester.tap(find.byKey(const Key('dev-button')));
      await tester.pump();
      expect(find.byKey(const Key('tab-connection')), findsOneWidget);
    },
  );

  testWidgets(
    '[DEV-002] joining again while Studio is closed says so, and does not ask for a number',
    (tester) async {
      final phone = FakePhone();
      await tester.pumpWidget(app(phones: FakeDirectory(stored: phone)));
      await settle(tester);
      await tester.tap(find.text('Shop'));
      await settle(tester);
      await tester.tap(find.byKey(const Key('number-42')));
      await settle(tester);
      phone.joinError = const DevPhoneException(
        DevPhoneFailure.noLiveSession,
        'PLX-9211',
      );
      await tester.tap(find.byKey(const Key('dev-button')));
      await settle(tester);
      await tester.tap(find.byKey(const Key('reconnect')));
      await settle(tester);
      expect(find.text('Pick the number shown in Studio'), findsNothing);
      expect(
        find.text('Open Shop in Studio; this phone joins again by itself.'),
        findsOneWidget,
      );
      // It tries again by itself, here after the wait.
      phone.joinError = null;
      phone.needsNumber = false;
      await tester.pump(rejoinInterval);
      await settle(tester);
      expect(paired, [_link, _link]);
    },
  );

  testWidgets(
    '[DEV-002] a phone that joined the session before opens the app without a number',
    (tester) async {
      final phone = FakePhone(needsNumber: false);
      await tester.pumpWidget(app(phones: FakeDirectory(stored: phone)));
      await settle(tester);
      await tester.tap(find.text('Shop'));
      await settle(tester);
      expect(find.text('Pick the number shown in Studio'), findsNothing);
      expect(paired, [_link]);
      expect(find.text('Opening Shop…'), findsOneWidget);
    },
  );

  testWidgets(
    '[DEV-002] without the app open in Studio, the tap says to open it',
    (tester) async {
      final phone = FakePhone()
        ..joinError = const DevPhoneException(
          DevPhoneFailure.noLiveSession,
          'PLX-9211',
        );
      await tester.pumpWidget(app(phones: FakeDirectory(stored: phone)));
      await settle(tester);
      await tester.tap(find.text('Bank'));
      await settle(tester);
      expect(find.textContaining('Open Bank in Studio first'), findsOneWidget);
      expect(paired, isEmpty);
    },
  );

  testWidgets(
    '[DEV-002] a phone whose sign-in lapsed is back at the connect screen',
    (tester) async {
      final phone = FakePhone()
        ..appsError = const DevPhoneException(
          DevPhoneFailure.signedOut,
          'expired',
        );
      await tester.pumpWidget(app(phones: FakeDirectory(stored: phone)));
      await settle(tester);
      expect(find.text('Plux Dev'), findsWidgets);
      expect(find.textContaining('This phone was signed out'), findsOneWidget);
    },
  );

  testWidgets(
    '[DEV-001] a runtime that does not start is reported, and the list stays',
    (tester) async {
      await tester.pumpWidget(
        app(
          phones: FakeDirectory(stored: FakePhone(needsNumber: false)),
          start: (_) async => throw StateError('no keys'),
        ),
      );
      await settle(tester);
      await tester.tap(find.text('Shop'));
      await settle(tester);
      expect(find.textContaining('Shop could not start'), findsOneWidget);
      expect(find.text('Your apps'), findsWidgets);
    },
  );

  test('[DEV-002] a pairing code names the app to open', () {
    // A token's three parts; only the middle one, {"app":"app_9"}, is read.
    final payload = base64Url
        .encode(utf8.encode('{"app":"app_9"}'))
        .replaceAll('=', '');
    String linkOf(String token) =>
        'plux-dev://pair?server=https%3A%2F%2Fa.b&token=$token';
    expect(pairingAppOf(linkOf('h.$payload.s')), 'app_9');
    expect(pairingAppOf(linkOf('nope')), isNull);
    expect(pairingAppOf('not a link'), isNull);
  });

  testWidgets(
    '[DEV-004] a kept app is listed with when it was updated and opens without Studio, not live',
    (tester) async {
      final phone = FakePhone()..trusted.add('app_2');
      kept = [bank];
      openAnswer = bank;
      PluxConfig? started;
      await tester.pumpWidget(
        app(
          phones: FakeDirectory(stored: phone),
          start: (config) async {
            started = config;
            return null;
          },
        ),
      );
      await settle(tester);
      expect(find.text('Kept, updated 8 Dec, 14:05'), findsOneWidget);
      expect(find.text('Open in Studio'), findsOneWidget);
      await tester.tap(find.text('Bank'));
      await settle(tester);
      // No session: no join, no number, no pairing.
      expect(phone.calls, isNot(contains('join:app_2')));
      expect(paired, isEmpty);
      // The runtime of the kept app, with the key the phone trusts for it.
      expect(started!.appId, 'app_2');
      expect(started!.environment, 'development');
      expect(started!.rootKeys, [_devKey]);
      expect(opened, [
        [_devKey],
      ]);
      // It says it is not live.
      expect(find.text('Offline'), findsOneWidget);
      await tester.tap(find.byKey(const Key('dev-button')));
      await settle(tester);
      expect(find.textContaining('Not live'), findsOneWidget);
      expect(find.textContaining('8 Dec, 14:05'), findsWidgets);
      // Joining from there continues live.
      expect(find.text('Join again'), findsOneWidget);
      await tester.tap(find.byKey(const Key('reconnect')));
      await settle(tester);
      await tester.tap(find.byKey(const Key('number-42')));
      await settle(tester);
      expect(phone.calls, contains('join:app_2'));
      expect(paired, [_link]);
    },
  );

  testWidgets(
    "[DEV-004] while Studio's server can't be reached, kept apps are listed and open",
    (tester) async {
      final phone = FakePhone()
        ..trusted.add('app_2')
        ..appsError = const DevPhoneException(
          DevPhoneFailure.unreachable,
          'offline',
        );
      kept = [bank];
      openAnswer = bank;
      PluxConfig? started;
      await tester.pumpWidget(
        app(
          phones: FakeDirectory(stored: phone),
          start: (config) async {
            started = config;
            return null;
          },
        ),
      );
      await settle(tester);
      expect(find.textContaining("can't be reached"), findsOneWidget);
      expect(find.text('Bank'), findsOneWidget);
      expect(find.text('Shop'), findsNothing);
      // Nothing is forgotten for want of a list.
      expect(forgotten, isEmpty);
      await tester.tap(find.text('Bank'));
      await settle(tester);
      expect(started?.appId, 'app_2');
      expect(opened, hasLength(1));
      expect(paired, isEmpty);
    },
  );

  testWidgets(
    '[DEV-004] an app open in Studio shows its kept version at once, then continues live',
    (tester) async {
      final phone = FakePhone();
      final shop = PluxKeptDevApp(
        appId: 'app_1',
        environment: 'development',
        channel: 'main',
        name: 'Shop',
        sequence: 9,
        updatedAt: DateTime(2026, 12, 7, 9),
      );
      kept = [shop];
      openAnswer = shop;
      await tester.pumpWidget(app(phones: FakeDirectory(stored: phone)));
      await settle(tester);
      expect(
        find.text('Open in Studio · kept, updated 7 Dec, 09:00'),
        findsOne,
      );
      await tester.tap(find.text('Shop'));
      await settle(tester);
      await tester.tap(find.byKey(const Key('number-42')));
      await settle(tester);
      expect(steps, ['openKept', 'pair']);
      expect(paired, [_link]);
    },
  );

  PluxKeptDevApp keptShop() => PluxKeptDevApp(
    appId: 'app_1',
    environment: 'development',
    channel: 'main',
    name: 'Shop',
    sequence: 9,
    updatedAt: DateTime(2026, 12, 7, 9),
  );

  testWidgets(
    '[DEV-004] an app open in Studio runs its kept version while it pairs, then continues live (ADR-0119)',
    (tester) async {
      kept = [keptShop()];
      openAnswer = kept.first;
      final gate = pairGate = Completer<void>();
      await tester.pumpWidget(app(phones: FakeDirectory(stored: FakePhone())));
      await settle(tester);
      await tester.tap(find.text('Shop'));
      await settle(tester);
      await tester.tap(find.byKey(const Key('number-42')));
      await settle(tester);

      // The pairing is under way: the kept version already runs, and says
      // it is connecting, not offline.
      expect(steps, ['openKept', 'pair']);
      expect(find.byKey(const Key('dev-button')), findsOneWidget);
      expect(find.text('Connecting'), findsOneWidget);
      await tester.tap(find.byKey(const Key('dev-button')));
      await settle(tester);
      expect(find.textContaining('Joining Studio'), findsOneWidget);

      gate.complete();
      await settle(tester);

      expect(paired, [_link]);
      expect(find.textContaining('Joining Studio'), findsNothing);
      expect(find.byKey(const Key('dev-button')), findsOneWidget);
    },
  );

  testWidgets(
    '[DEV-004] a kept version keeps running when its pairing is refused, and says why (ADR-0119)',
    (tester) async {
      kept = [keptShop()];
      openAnswer = kept.first;
      pairFailure = StateError('no session');
      var starts = 0;
      await tester.pumpWidget(
        app(
          phones: FakeDirectory(stored: FakePhone()),
          start: (_) async {
            starts++;
            return null;
          },
        ),
      );
      await settle(tester);
      await tester.tap(find.text('Shop'));
      await settle(tester);
      await tester.tap(find.byKey(const Key('number-42')));
      await settle(tester);

      expect(starts, 1);
      expect(find.byKey(const Key('dev-button')), findsOneWidget);
      await tester.tap(find.byKey(const Key('dev-button')));
      await settle(tester);
      expect(
        find.textContaining('The session refused this phone (unavailable).'),
        findsOneWidget,
      );
      expect(find.textContaining('Not live'), findsOneWidget);
    },
  );

  testWidgets(
    '[DEV-004] leaving a kept version while it pairs ends that pairing once it is made (ADR-0119)',
    (tester) async {
      kept = [keptShop()];
      openAnswer = kept.first;
      final gate = pairGate = Completer<void>();
      await tester.pumpWidget(app(phones: FakeDirectory(stored: FakePhone())));
      await settle(tester);
      await tester.tap(find.text('Shop'));
      await settle(tester);
      await tester.tap(find.byKey(const Key('number-42')));
      await settle(tester);
      await tester.tap(find.byKey(const Key('dev-button')));
      await settle(tester);
      await tester.tap(find.byKey(const Key('leave')));
      await settle(tester);
      expect(find.text('Your apps'), findsWidgets);
      expect(ended, isEmpty);

      gate.complete();
      await settle(tester);

      expect(ended, [_link]);
    },
  );

  testWidgets(
    '[DEV-004] an app opened while the one left still pairs starts once that one has stopped (ADR-0119)',
    (tester) async {
      kept = [keptShop(), bank];
      openAnswer = kept.first;
      final gate = pairGate = Completer<void>();
      final order = <String>[];
      await tester.pumpWidget(
        app(
          phones: FakeDirectory(stored: FakePhone()..trusted.add('app_2')),
          start: (config) async {
            order.add('start ${config.appId}');
            return null;
          },
          stop: () async => order.add('stop'),
        ),
      );
      await settle(tester);
      await tester.tap(find.text('Shop'));
      await settle(tester);
      await tester.tap(find.byKey(const Key('number-42')));
      await settle(tester);
      await tester.tap(find.byKey(const Key('dev-button')));
      await settle(tester);
      await tester.tap(find.byKey(const Key('leave')));
      await settle(tester);
      openAnswer = bank;
      await tester.tap(find.text('Bank'));
      await settle(tester);
      expect(order, ['start app_1']);

      gate.complete();
      await settle(tester);

      expect(order, ['start app_1', 'stop', 'start app_2']);
      expect(find.byKey(const Key('dev-button')), findsOneWidget);
    },
  );

  testWidgets(
    "[DEV-004] a kept app's update time is never cut off on a narrow phone (build log row 408)",
    (tester) async {
      tester.view
        ..physicalSize = const Size(360, 780)
        ..devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      kept = [
        PluxKeptDevApp(
          appId: 'app_1',
          environment: 'development',
          channel: 'main',
          name: 'Shop',
          sequence: 9,
          updatedAt: DateTime(2026, 12, 7, 9),
        ),
      ];
      await tester.pumpWidget(app(phones: FakeDirectory(stored: FakePhone())));
      await settle(tester);
      final status = tester.renderObject<RenderParagraph>(
        find.text('Open in Studio · kept, updated 7 Dec, 09:00'),
      );
      expect(status.didExceedMaxLines, isFalse);
    },
  );

  testWidgets(
    '[DEV-004] a kept app whose key the phone no longer trusts is forgotten, not opened',
    (tester) async {
      kept = [bank];
      openAnswer = bank;
      PluxConfig? started;
      await tester.pumpWidget(
        app(
          phones: FakeDirectory(stored: FakePhone()),
          start: (config) async {
            started = config;
            return null;
          },
        ),
      );
      await settle(tester);
      await tester.tap(find.text('Bank'));
      await settle(tester);
      expect(started, isNull);
      expect(forgotten, ['app_2']);
      expect(find.textContaining('could not open its kept version'), findsOne);
    },
  );

  testWidgets(
    '[DEV-004] a kept version that does not verify is forgotten and said',
    (tester) async {
      kept = [bank];
      var stopped = false;
      await tester.pumpWidget(
        DevApp(
          phones: FakeDirectory(stored: FakePhone()..trusted.add('app_2')),
          startRuntime: (_) async => null,
          stopRuntime: () async => stopped = true,
          scope: (child) => child,
          entryRoute: () => ValueNotifier<String?>(null),
          newSession: fakeSession,
          diagnostics: _Diagnostics.new,
          keptApps: () async => kept,
          openKept: (keys) async => throw const PluxException(
            PluxErrorCode.devBundleSignatureInvalid,
            'no signature verifies',
          ),
          forgetApps: ({appId}) async {
            // The runtime is stopped before its app is forgotten.
            expect(stopped, isTrue);
            forgotten.add(appId);
          },
        ),
      );
      await settle(tester);
      await tester.tap(find.text('Bank'));
      await settle(tester);
      expect(forgotten, ['app_2']);
      expect(find.textContaining('could not open its kept version'), findsOne);
      expect(find.text('Your apps'), findsWidgets);
    },
  );

  testWidgets('[DEV-004] signing the phone out forgets every kept app', (
    tester,
  ) async {
    final phone = FakePhone();
    kept = [bank];
    await tester.pumpWidget(app(phones: FakeDirectory(stored: phone)));
    await settle(tester);
    await tester.tap(find.byKey(const Key('menu')));
    await settle(tester);
    await tester.tap(find.text('Sign this phone out'));
    await settle(tester);
    expect(phone.calls, contains('signOut'));
    expect(forgotten, [null]);
  });

  testWidgets(
    '[DEV-004] a phone whose sign-in was revoked forgets every kept app',
    (tester) async {
      final phone = FakePhone()
        ..appsError = const DevPhoneException(
          DevPhoneFailure.signedOut,
          'revoked',
        );
      kept = [bank];
      await tester.pumpWidget(app(phones: FakeDirectory(stored: phone)));
      await settle(tester);
      expect(find.textContaining('This phone was signed out'), findsOneWidget);
      expect(forgotten, [null]);
    },
  );

  testWidgets('[DEV-004] connecting the phone again forgets every kept app', (
    tester,
  ) async {
    final claim = FakeClaim(FakePhone());
    await tester.pumpWidget(app(phones: FakeDirectory(claimed: claim)));
    await settle(tester);
    await tester.tap(find.byKey(const Key('scan')));
    await settle(tester);
    await tester.tap(find.byKey(const Key('number-42')));
    await settle(tester);
    expect(forgotten, [null]);
    expect(find.text('Your apps'), findsWidgets);
  });

  testWidgets('[DEV-004] a kept app the server no longer lists is forgotten', (
    tester,
  ) async {
    kept = [
      bank,
      PluxKeptDevApp(
        appId: 'app_3',
        environment: 'development',
        channel: 'main',
        name: 'Gone',
        sequence: 1,
        updatedAt: DateTime(2026, 12, 1),
      ),
    ];
    await tester.pumpWidget(app(phones: FakeDirectory(stored: FakePhone())));
    await settle(tester);
    expect(forgotten, ['app_3']);
    expect(find.text('Gone'), findsNothing);
    expect(find.text('Kept, updated 8 Dec, 14:05'), findsOneWidget);
  });

  testWidgets(
    '[DEV-001] a native screen or action the app opens says it runs only in '
    "the app's own build",
    (tester) async {
      // The Dev app has no host code: a page that opens the app's native
      // sign-in, or runs its custom action, did nothing on the phone and only
      // Studio's console said why (build log row 416).
      final diagnostics = _Diagnostics();
      void report(PluxErrorCode code) => diagnostics.log.value = [
        ...diagnostics.log.value,
        PluxDiagnostic(
          at: DateTime(2026, 12, 10, 4),
          error: PluxException(code, 'not registered'),
        ),
      ];
      await tester.pumpWidget(
        app(
          phones: FakeDirectory(stored: FakePhone()),
          diagnostics: () => diagnostics,
        ),
      );
      await settle(tester);
      await tester.tap(find.text('Shop'));
      await settle(tester);
      await tester.tap(find.byKey(const Key('number-42')));
      await settle(tester);
      const screen =
          "This screen is native to the app: it opens in the app's own build, "
          'not in Plux Dev.';
      const action =
          "This action is native to the app: it runs in the app's own build, "
          'not in Plux Dev.';
      // A problem of another kind says nothing.
      report(PluxErrorCode.stateWriteTypeMismatch);
      await settle(tester);
      expect(find.byKey(const Key('native-notice')), findsNothing);
      report(PluxErrorCode.nativeRouteNotRegistered);
      await settle(tester);
      expect(find.text(screen), findsOneWidget);
      final notice = tester.getSemantics(
        find.byKey(const Key('native-notice')),
      );
      expect(notice.flagsCollection.isLiveRegion, isTrue);
      await tester.pump(const Duration(seconds: 6));
      expect(find.byKey(const Key('native-notice')), findsNothing);
      report(PluxErrorCode.nativeActionNotRegistered);
      await settle(tester);
      expect(find.text(action), findsOneWidget);
      await tester.pump(const Duration(seconds: 6));
      expect(find.byKey(const Key('native-notice')), findsNothing);
    },
  );

  testWidgets(
    '[DEV-005] the sheet stands in a signed-in user, the app shows it, and it '
    'ends with the session',
    (tester) async {
      // A page behind a sign-in guard redirected to the app's native sign-in,
      // which the Dev app cannot run (build log row 417).
      final set = <PluxAuthDelegate?>[];
      await tester.pumpWidget(
        app(
          phones: FakeDirectory(stored: FakePhone()),
          setAuthDelegate: set.add,
        ),
      );
      await settle(tester);
      await tester.tap(find.text('Shop'));
      await settle(tester);
      await tester.tap(find.byKey(const Key('number-42')));
      await settle(tester);
      expect(find.byKey(const Key('stand-in-chip')), findsNothing);
      await tester.tap(find.byKey(const Key('dev-button')));
      await settle(tester);
      final control = find.byKey(const Key('stand-in'));
      await tester.ensureVisible(control);
      await settle(tester);
      await tester.tap(control);
      await settle(tester);
      final user = set.single!;
      expect(user.isAuthenticated, isTrue);
      expect(await user.accessToken(), isNull);
      // Over the app while it stands in, the sheet closed.
      await tester.tapAt(const Offset(20, 60));
      await settle(tester);
      expect(find.byKey(const Key('stand-in-chip')), findsOneWidget);
      expect(find.text('Stand-in user'), findsOneWidget);
      // Joining again is a new session: the stand-in ended with the old one.
      // The sheet opens where it was left, scrolled to the stand-in.
      await tester.tap(find.byKey(const Key('dev-button')));
      await settle(tester);
      await tester.scrollUntilVisible(
        find.byKey(const Key('reconnect')),
        -100,
        scrollable: find
            .descendant(
              of: find.byKey(const Key('dev-panel')),
              matching: find.byType(Scrollable),
            )
            .first,
      );
      await settle(tester);
      await tester.tap(find.byKey(const Key('reconnect')));
      await settle(tester);
      await tester.tap(find.byKey(const Key('number-42')));
      await settle(tester);
      expect(set, [isA<PluxAuthDelegate>(), isNull]);
      expect(find.byKey(const Key('stand-in-chip')), findsNothing);
      // Standing in again, then leaving the app, ends it too.
      await tester.ensureVisible(control);
      await settle(tester);
      await tester.tap(control);
      await settle(tester);
      expect(set, hasLength(3));
      await tester.scrollUntilVisible(
        find.byKey(const Key('leave')),
        -100,
        scrollable: find
            .descendant(
              of: find.byKey(const Key('dev-panel')),
              matching: find.byType(Scrollable),
            )
            .first,
      );
      await settle(tester);
      await tester.tap(find.byKey(const Key('leave')));
      await settle(tester);
      expect(set, hasLength(4));
      expect(set.last, isNull);
      expect(find.text('Your apps'), findsWidgets);
    },
  );

  testWidgets(
    '[DEV-030] [STU-131] the sheet turns inspect mode on: a tap on the app '
    'then selects its widget for Studio instead of acting, until the sheet '
    'turns it off (build log row 498)',
    (tester) async {
      await tester.pumpWidget(app(phones: FakeDirectory(stored: FakePhone())));
      await settle(tester);
      await tester.tap(find.text('Shop'));
      await settle(tester);
      await tester.tap(find.byKey(const Key('number-42')));
      await settle(tester);
      DevNodeHost host() =>
          tester.widget<DevToolsLayer>(find.byType(DevToolsLayer)).host;
      expect(host().inspecting, isFalse);
      expect(find.byKey(DevToolsLayer.barrierKey), findsNothing);

      await tester.tap(find.byKey(const Key('dev-button')));
      await settle(tester);
      final control = find.byKey(const Key('inspect'));
      await tester.ensureVisible(control);
      await settle(tester);
      await tester.tap(control);
      await settle(tester);
      expect(host().inspecting, isTrue);
      // The sheet closed: the next tap lands on the app, under the barrier
      // that selects the widget there.
      expect(find.byKey(const Key('dev-scrim')), findsNothing);
      expect(find.byKey(DevToolsLayer.barrierKey), findsOneWidget);

      await tester.tap(find.byKey(const Key('dev-button')));
      await settle(tester);
      await tester.ensureVisible(control);
      await settle(tester);
      await tester.tap(control);
      await settle(tester);
      expect(host().inspecting, isFalse);
      expect(find.byKey(DevToolsLayer.barrierKey), findsNothing);
    },
  );

  testWidgets(
    '[DEV-030] back with the sheet open, after it turned inspect mode off, '
    'closes only the sheet and leaves the app page (build log row 508)',
    (tester) async {
      await tester.pumpWidget(app(phones: FakeDirectory(stored: FakePhone())));
      await settle(tester);
      await tester.tap(find.text('Shop'));
      await settle(tester);
      await tester.tap(find.byKey(const Key('number-42')));
      await settle(tester);
      final control = find.byKey(const Key('inspect'));
      Future<void> toggle() async {
        await tester.tap(find.byKey(const Key('dev-button')));
        await settle(tester);
        await tester.ensureVisible(control);
        await settle(tester);
        await tester.tap(control);
        await settle(tester);
      }

      await toggle(); // on: the sheet closes
      await toggle(); // off: the sheet stays open
      expect(find.byKey(const Key('dev-scrim')), findsOneWidget);
      final page = find.byKey(const Key('dev-button')); // dev-button stays
      expect(page, findsOneWidget);
      final before = tester
          .widgetList<Text>(find.byType(Text, skipOffstage: false))
          .map((t) => t.data)
          .toSet();

      await tester.binding.handlePopRoute();
      await settle(tester);
      expect(find.byKey(const Key('dev-scrim')), findsNothing);
      final after = tester
          .widgetList<Text>(find.byType(Text, skipOffstage: false))
          .map((t) => t.data)
          .toSet();
      expect(after.containsAll(before.difference({null})), isTrue);
    },
  );

  testWidgets('[DEV-005] a release or profile build offers no stand-in user', (
    tester,
  ) async {
    final set = <PluxAuthDelegate?>[];
    await tester.pumpWidget(
      app(
        phones: FakeDirectory(stored: FakePhone()),
        setAuthDelegate: set.add,
        debugBuild: false,
      ),
    );
    await settle(tester);
    await tester.tap(find.text('Shop'));
    await settle(tester);
    await tester.tap(find.byKey(const Key('number-42')));
    await settle(tester);
    await tester.tap(find.byKey(const Key('dev-button')));
    await settle(tester);
    expect(find.byKey(const Key('tab-connection')), findsOneWidget);
    expect(find.byKey(const Key('stand-in')), findsNothing);
    expect(set, isEmpty);
  });

  test('[DEV-004] when a kept app was updated reads as a day and a time', () {
    expect(keptWhen(DateTime(2026, 12, 8, 14, 5)), '8 Dec, 14:05');
    expect(keptWhen(DateTime(2027, 1, 31, 9, 0)), '31 Jan, 09:00');
  });
}
