// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/src/sealed/phone_hints.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  const channel = MethodChannel('dev.plux/runtime');
  final messenger =
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
  setUp(() => debugDefaultTargetPlatformOverride = TargetPlatform.android);
  tearDown(() {
    debugDefaultTargetPlatformOverride = null;
    messenger.setMockMethodCallHandler(channel, null);
  });

  test('says yes, no, or unknown for what the platform leaves out '
      '[SEC-113]', () async {
    messenger.setMockMethodCallHandler(channel, (call) async {
      expect(call.method, 'phoneHints');
      return {'call': true, 'remote': false};
    });
    expect(await readPhoneHints(PluxPhoneHint.values.toSet()), {
      'call': 'yes',
      'screen': 'unknown',
      'remote': 'no',
    });
  });

  test('a platform that fails or does not answer delays no call and is '
      'unknown [SEC-113]', () async {
    messenger.setMockMethodCallHandler(
      channel,
      (_) async => throw PlatformException(code: 'x'),
    );
    expect(await readPhoneHints({PluxPhoneHint.call}), {'call': 'unknown'});
    messenger.setMockMethodCallHandler(
      channel,
      (_) => Future.delayed(const Duration(seconds: 1), () => {'call': true}),
    );
    expect(
      await readPhoneHints({
        PluxPhoneHint.call,
      }, timeout: const Duration(milliseconds: 10)),
      {'call': 'unknown'},
    );
  });
}
