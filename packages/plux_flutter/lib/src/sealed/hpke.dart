// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// The sending side of HPKE (RFC 9180) as sealed calls use it (SEC-033,
/// ADR-0150): base mode, DHKEM(P-256, HKDF-SHA256), HKDF-SHA256,
/// AES-256-GCM, one message for each context, and the exporter for the key
/// of the answer. The key agreement is the platform's
/// ([PlatformEncapsulation]), AES-GCM is the runtime's [Aead].
library;

import 'dart:convert';
import 'dart:typed_data';

import 'package:crypto/crypto.dart';
import 'package:flutter/services.dart';
import 'package:plux_flutter/src/platform/runtime_channel.dart';
import 'package:plux_flutter/src/security/aead.dart';
import 'package:plux_flutter/src/security/p256.dart';
import 'package:plux_flutter/src/security/software_keys.dart'
    show softwareEphemeral;

/// The result of an agreement with a fresh key: that key's public point, 65
/// bytes, and the shared x coordinate, 32 bytes.
typedef Encapsulated = ({Uint8List enc, Uint8List dh});

/// Makes a fresh key and agrees with the receiver's.
abstract interface class Encapsulation {
  /// Agrees with [receiver], an uncompressed point of P-256.
  Future<Encapsulated> agree(Uint8List receiver);
}

/// The platform's own ECDH: the JCA provider on Android, CryptoKit on iOS.
/// Where the runtime has no platform side (desktop hosts and tests), the
/// agreement is computed in Dart.
final class PlatformEncapsulation implements Encapsulation {
  /// Creates the encapsulation.
  const PlatformEncapsulation();

  static const _channel = RuntimeChannel();

  @override
  Future<Encapsulated> agree(Uint8List receiver) async {
    if (!isP256PublicKey(receiver)) {
      throw ArgumentError('the receiver is no point of P-256');
    }
    final Object? reply;
    try {
      reply = await _channel.invokeMethod<Object?>('keyEphemeralAgree', {
        'peer': receiver,
      });
    } on MissingPluginException {
      return softwareEphemeral(receiver);
    }
    if (reply is! Map) throw StateError('malformed reply of keyEphemeralAgree');
    final enc = reply['enc'];
    final dh = reply['dh'];
    if (enc is! Uint8List ||
        dh is! Uint8List ||
        dh.length != 32 ||
        !isP256PublicKey(enc)) {
      throw StateError('malformed reply of keyEphemeralAgree');
    }
    return (enc: enc, dh: dh);
  }
}

final Uint8List _kemId = Uint8List.fromList([...utf8.encode('KEM'), 0, 0x10]);
final Uint8List _suiteId = Uint8List.fromList([
  ...utf8.encode('HPKE'),
  0, 0x10, 0, 1, 0, 2, //
]);
final List<int> _version = utf8.encode('HPKE-v1');

Uint8List _extract(Uint8List id, List<int> salt, String label, List<int> ikm) =>
    Uint8List.fromList(
      // RFC 5869: an absent salt is a string of zeros, as HMAC pads it.
      Hmac(
        sha256,
        salt.isEmpty ? Uint8List(32) : salt,
      ).convert([..._version, ...id, ...utf8.encode(label), ...ikm]).bytes,
    );

Uint8List _expand(
  Uint8List id,
  Uint8List prk,
  String label,
  List<int> info,
  int length,
) {
  final full = [
    length >> 8,
    length & 0xff,
    ..._version,
    ...id,
    ...utf8.encode(label),
    ...info,
  ];
  final hmac = Hmac(sha256, prk);
  final out = BytesBuilder(copy: false);
  var block = const <int>[];
  for (var i = 1; out.length < length; i++) {
    block = hmac.convert([...block, ...full, i]).bytes;
    out.add(block);
  }
  return Uint8List.sublistView(out.takeBytes(), 0, length);
}

/// The context of one sealed message.
final class HpkeContext {
  HpkeContext._(this.enc, this._key, this._nonce, this._exporter);

  /// Sets up a context for [receiver] with [info].
  static Future<HpkeContext> create(
    Uint8List receiver,
    Uint8List info, {
    Encapsulation encapsulation = const PlatformEncapsulation(),
  }) async {
    final (:enc, :dh) = await encapsulation.agree(receiver);
    final shared = _expand(
      _kemId,
      _extract(_kemId, const [], 'eae_prk', dh),
      'shared_secret',
      [...enc, ...receiver],
      32,
    );
    dh.fillRange(0, dh.length, 0);
    final context = [
      0,
      ..._extract(_suiteId, const [], 'psk_id_hash', const []),
      ..._extract(_suiteId, const [], 'info_hash', info),
    ];
    final secret = _extract(_suiteId, shared, 'secret', const []);
    return HpkeContext._(
      enc,
      _expand(_suiteId, secret, 'key', context, 32),
      _expand(_suiteId, secret, 'base_nonce', context, 12),
      HpkeExporter(_expand(_suiteId, secret, 'exp', context, 32)),
    );
  }

  /// The encapsulated key.
  final Uint8List enc;
  final Uint8List _key;
  final Uint8List _nonce;
  final HpkeExporter _exporter;
  var _used = false;

  /// Seals the one message of this context. The key is erased afterwards, so
  /// that key and nonce are never used again.
  Uint8List seal(Aead aead, Uint8List aad, Uint8List plaintext) {
    if (_used) throw StateError('a context seals one message');
    _used = true;
    final out = aead.seal(_key, _nonce, plaintext, aad);
    _key.fillRange(0, _key.length, 0);
    return out;
  }

  /// The exporter of this context.
  HpkeExporter get exporter => _exporter;
}

/// The exporter of a context (RFC 9180 §5.3). It may cross isolates; it is
/// never logged.
final class HpkeExporter {
  /// Creates the exporter from its secret.
  const HpkeExporter(this._secret);

  final Uint8List _secret;

  /// A secret of [length] bytes for [context].
  Uint8List export(Uint8List context, int length) =>
      _expand(_suiteId, _secret, 'sec', context, length);

  @override
  String toString() => 'HpkeExporter([redacted])';
}
