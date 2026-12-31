// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/src/secure/platform.dart';
import 'package:plux_flutter/src/secure/secure_screen.dart';
import 'package:plux_flutter/src/security/confirmation_guard.dart';

void main() {
  final calls = <String>[];

  setUp(() {
    TestWidgetsFlutterBinding.ensureInitialized();
    calls.clear();
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
        .setMockMethodCallHandler(const MethodChannel('dev.plux/runtime'), (
          call,
        ) async {
          final on = (call.arguments as Map<Object?, Object?>)['enabled'];
          calls.add('${call.method} $on');
          return null;
        });
  });

  test('a mini app that leaves a secure page does not unprotect the page of '
      'the host [HST-020] [SEC-091]', () async {
    SecureScreen of() =>
        SecureScreen(const ChannelSecureScreenPlatform(), report: (_) {});
    final host = of().acquire();
    final mini = of().acquire();
    mini.release();
    await pumpEventQueue();
    expect(calls, isNot(contains('secureScreen false')));
    host.release();
    await pumpEventQueue();
    expect(calls.last, 'secureScreen false');
  });

  test('a confirmation that ends leaves another its guard '
      '[HST-020] [SEC-028]', () async {
    const host = PlatformConfirmationGuard();
    const mini = PlatformConfirmationGuard();
    await host.start();
    await mini.start();
    await mini.stop();
    expect(calls, isNot(contains('confirmationGuard false')));
    await host.stop();
    expect(calls.last, 'confirmationGuard false');
  });
}
