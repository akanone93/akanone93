// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'package:flutter_test/flutter_test.dart';
import 'package:plux_dev/dev.dart';
import 'package:plux_devtools/plux_devtools.dart';
import 'package:plux_flutter/plux_flutter.dart';

const _link =
    'plux-dev://pair?server=https%3A%2F%2Fplux.example.org&token=a.e30.c';

/// A dev session that pairs without a server.
PluxDevSession _session() => PluxDevSession(
  devRootKeys: const [],
  isAvailable: true,
  pairer: (link, {required devRootKeys, required extensions}) async =>
      (sessionId: 's1', deviceId: 'd1', close: () async {}),
);

/// The stand-in signed-in user of a dev session (DEV-005, ADR-0121, build
/// log row 417): pages behind a sign-in guard can be walked in the Dev app,
/// which has no auth delegate and no sign-in of its own.
void main() {
  late List<PluxAuthDelegate?> set;

  setUp(() => set = []);

  test(
    '[DEV-005] the stand-in user is signed in and never holds a token',
    () async {
      final session = _session();
      await session.pair(_link);
      final standIn = DevStandIn(session: session, setAuthDelegate: set.add);
      expect(standIn.start(), isTrue);
      expect(standIn.active.value, isTrue);
      final user = set.single!;
      expect(user.isAuthenticated, isTrue);
      // No token, now or after a refresh: a source that needs the user's
      // token still fails with PLX-5107 (HST-010).
      expect(await user.accessToken(), isNull);
      expect(await user.refresh(), isNull);
    },
  );

  test('[DEV-005] a release or profile build refuses the stand-in', () async {
    final session = _session();
    await session.pair(_link);
    final standIn = DevStandIn(
      session: session,
      setAuthDelegate: set.add,
      debugBuild: false,
    );
    expect(standIn.canStart, isFalse);
    expect(standIn.start(), isFalse);
    expect(standIn.active.value, isFalse);
    expect(set, isEmpty);
  });

  test('[DEV-005] the stand-in needs a dev session and ends with it', () async {
    final session = _session();
    final standIn = DevStandIn(session: session, setAuthDelegate: set.add);
    // Not paired: nothing to stand in for.
    expect(standIn.canStart, isFalse);
    expect(standIn.start(), isFalse);
    expect(set, isEmpty);
    await session.pair(_link);
    expect(standIn.start(), isTrue);
    await session.end();
    expect(standIn.active.value, isFalse);
    expect(set, [isA<PluxAuthDelegate>(), isNull]);
    // A later session starts without it.
    await session.pair(_link);
    expect(standIn.active.value, isFalse);
    expect(set, hasLength(2));
  });

  test("[DEV-005] the app's logout ends the stand-in", () async {
    final session = _session();
    await session.pair(_link);
    final standIn = DevStandIn(session: session, setAuthDelegate: set.add);
    standIn.start();
    set.first!.onLogout();
    expect(standIn.active.value, isFalse);
    expect(set, [isA<PluxAuthDelegate>(), isNull]);
  });

  test('[DEV-005] leaving the app ends the stand-in', () async {
    final session = _session();
    await session.pair(_link);
    final standIn = DevStandIn(session: session, setAuthDelegate: set.add);
    standIn.start();
    standIn.dispose();
    expect(set, [isA<PluxAuthDelegate>(), isNull]);
    await session.dispose();
  });

  test('[DEV-005] a stand-in with no runtime running is refused', () async {
    final session = _session();
    await session.pair(_link);
    final standIn = DevStandIn(
      session: session,
      setAuthDelegate: (_) => throw StateError('call Plux.initialize() first'),
    );
    expect(standIn.start(), isFalse);
    expect(standIn.active.value, isFalse);
  });
}
