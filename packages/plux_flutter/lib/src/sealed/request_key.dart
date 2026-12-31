// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// The key that signs the pass of each call to the application (SEC-110,
/// ADR-0152): P-256 in secure hardware, without a prompt, beside the DPoP
/// key.
library;

import 'dart:async';
import 'dart:typed_data';

import 'package:plux_flutter/src/sealed/key_document.dart' show hasLowS;
import 'package:plux_flutter/src/security/device_keys.dart';
import 'package:plux_flutter/src/security/p256.dart';

/// The request key of one app in one environment.
final class RequestKey {
  /// The key under [alias] of [keys]; [obtain] makes and enrols it when the
  /// device has none.
  RequestKey(this.keys, this.alias, this.obtain);

  /// Where the key lives.
  final DeviceKeys keys;

  /// Its alias.
  final String alias;

  /// Makes the key and has the server verify it.
  final Future<DeviceKey> Function() obtain;

  DeviceKey? _key;
  Future<DeviceKey>? _loading;

  /// The key, made on first use.
  Future<DeviceKey> get() async => _key ??= await (_loading ??= obtain()
      .whenComplete(() => _loading = null));

  /// Forgets the key that is held here, after a new registration made
  /// another.
  void forget() => _key = null;

  /// Signs [data]: ES256, 64 bytes, the low form of s.
  Future<({Uint8List signature, EcPublicKey key})> sign(Uint8List data) async {
    final key = await get();
    return (signature: lowS(await keys.sign(alias, data)), key: key.publicKey);
  }
}

/// The P-256 [signature] (r ‖ s) with the smaller of s and n − s, so that
/// one message has one signature that a reader accepts.
Uint8List lowS(Uint8List signature) {
  if (hasLowS(signature)) return signature;
  var s = p256Order - p256Int(signature.sublist(32));
  final out = Uint8List.fromList(signature);
  for (var i = 63; i >= 32; i--) {
    out[i] = (s & BigInt.from(0xff)).toInt();
    s >>= 8;
  }
  return out;
}
