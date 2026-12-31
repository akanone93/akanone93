// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/src/security/device_keys.dart';
import 'package:plux_flutter/src/security/dpop.dart';

/// Signs nothing that matters: the test compares what is signed.
final class _Keys implements DeviceKeys {
  @override
  Future<Uint8List> sign(String alias, Uint8List message) async =>
      Uint8List(64);

  @override
  Object? noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

void main() {
  test('writes the header and payload of every proof the server accepts '
      '[QA-003] [SEC-021]', () async {
    final set = jsonDecode(
      File('../../schema/testdata/dpop/vectors.json').readAsStringSync(),
    ) as Map<String, Object?>;
    final x = Uint8List(32)..fillRange(0, 32, 1);
    final y = Uint8List(32)..fillRange(0, 32, 2);
    String text(List<int> bytes) => base64Url.encode(bytes).replaceAll('=', '');
    String part(String jws, int i) =>
        utf8.decode(base64Url.decode(base64Url.normalize(jws.split('.')[i])));
    var told = 0;
    for (final v in (set['vectors']! as List).cast<Map<String, Object?>>()) {
      final phone = v['phone'] as Map<String, Object?>?;
      expect(phone != null, v['accept'], reason: '${v['name']}');
      if (phone == null) continue;
      told++;
      final proofs = DpopProofs(
        keys: _Keys(),
        alias: 'dpop',
        publicKey: EcPublicKey(x, y),
        now: () =>
            DateTime.fromMillisecondsSinceEpoch((phone['iat']! as int) * 1000),
        newJti: () => phone['jti']! as String,
      );
      final proof = await proofs.proof(
        method: phone['method']! as String,
        uri: Uri.parse(phone['uri']! as String),
        accessToken: phone['accessToken'] as String?,
        nonce: phone['nonce'] as String?,
      );
      expect(
        part(proof, 0),
        (v['header']! as String)
            .replaceAll('{x}', text(x))
            .replaceAll('{y}', text(y)),
        reason: '${v['name']}',
      );
      expect(part(proof, 1), v['payload'], reason: '${v['name']}');
    }
    expect(told, greaterThan(3));
  });
}
