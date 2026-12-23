// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'package:e2e_native/e2e_native.dart';
import 'package:flutter_test/flutter_test.dart';

/// The app's configuration from its build settings.
void main() {
  const key =
      'k1:00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff';

  test('reads the embedded root keys [HST-032]', () {
    final keys = parseRootKeys('$key, ');
    expect((keys.single.keyId, keys.single.algorithm), ('k1', 'ed25519'));
    expect(keys.single.publicKey.sublist(0, 3), [0x00, 0x11, 0x22]);
    expect(parseRootKeys(''), isEmpty);
  });

  test('refuses a malformed root key [HST-032]', () {
    for (final bad in ['abcd', 'k1:abcd', ':$key', 'k1:${'g' * 64}']) {
      expect(() => parseRootKeys(bad), throwsFormatException, reason: bad);
    }
  });

  test('refuses to start without an app ID [HST-031]', () {
    expect(() => configFromEnvironment(NativeHost()), throwsFormatException);
  });
}
