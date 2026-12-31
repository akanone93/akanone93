// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// The key document of an application (SEC-034, ADR-0150): the public keys
/// to which the runtime seals, signed by one of two roots that are built
/// into the host app. The way on which it came is not trusted.
library;

import 'dart:convert';
import 'dart:typed_data';

import 'package:plux_flutter/src/sealed/sealed_call.dart';
import 'package:plux_flutter/src/security/p256.dart';
import 'package:plux_flutter/src/verify/jcs.dart';

/// Why a key document is refused.
enum KeyDocumentFault {
  /// Size, form, type or an unknown member.
  form,

  /// Not signed by one of the two roots.
  signature,

  /// Another application or environment.
  application,

  /// A lower number than the highest one seen.
  older,

  /// A version or method that the runtime does not know.
  weaker,

  /// No key for sealing that is still valid.
  ended,
}

/// A refused key document.
final class KeyDocumentRefused implements Exception {
  /// Creates the refusal.
  const KeyDocumentRefused(this.fault);

  /// The first check that was not passed.
  final KeyDocumentFault fault;

  @override
  String toString() => 'KeyDocumentRefused(${fault.name})';
}

/// A public key of an application.
final class ApplicationKey {
  /// Creates the key.
  const ApplicationKey(this.purpose, this.id, this.public, this.endMs);

  /// What it is for: `channel` seals calls; others belong to the application.
  final String purpose;

  /// Its name.
  final String id;

  /// An uncompressed point of P-256.
  final Uint8List public;

  /// From this instant on, in milliseconds, it is not used.
  final int endMs;
}

/// A checked key document.
final class KeyDocument {
  const KeyDocument._(this.number, this.keys);

  /// Checks and reads [text].
  ///
  /// Throws [KeyDocumentRefused] with the first check that is not passed.
  factory KeyDocument.read(
    String text, {
    required String label,
    required String application,
    required String environment,
    required Map<String, Uint8List> roots,
    required int lastNumber,
    required DateTime now,
  }) {
    Never refuse(KeyDocumentFault f) => throw KeyDocumentRefused(f);
    final payload = openSigned(text, type: '$label-keys', roots: roots);
    final _Payload p;
    try {
      p = _Payload.read(payload);
    } on FormatException {
      refuse(KeyDocumentFault.form);
    }
    if (p.application != application || p.environment != environment) {
      refuse(KeyDocumentFault.application);
    }
    if (p.number < lastNumber) refuse(KeyDocumentFault.older);
    if (p.versions.isEmpty ||
        p.versions.any((v) => v != '$sealedVersion') ||
        p.methods.isEmpty ||
        p.methods.any((m) => m != sealedMethod)) {
      refuse(KeyDocumentFault.weaker);
    }
    final document = KeyDocument._(p.number, p.keys);
    if (document.key(channel, now) == null) refuse(KeyDocumentFault.ended);
    return document;
  }

  /// The longest document.
  static const int maxLength = 16 * 1024;

  /// The purpose of the keys that open sealed calls.
  static const String channel = 'channel';

  /// The purpose of the key that seals a typed secret (SEC-112).
  static const pin = 'pin';

  /// Its number, which only goes up.
  final int number;

  /// Its keys, ended ones included.
  final List<ApplicationKey> keys;

  /// The key for [purpose] that ends last, or null when all have ended.
  ApplicationKey? key(String purpose, DateTime now) {
    ApplicationKey? found;
    for (final k in keys) {
      if (k.purpose == purpose &&
          k.endMs > now.millisecondsSinceEpoch &&
          k.endMs > (found?.endMs ?? 0)) {
        found = k;
      }
    }
    return found;
  }
}

/// Whether a raw ES256 [signature] has the low form of `s`, so that a
/// statement has exactly one text.
bool hasLowS(Uint8List signature) =>
    signature.length == 64 &&
    p256Int(signature.sublist(32)) <= (p256Order >> 1);

final class _Payload {
  const _Payload(
    this.application,
    this.environment,
    this.number,
    this.versions,
    this.methods,
    this.keys,
  );

  factory _Payload.read(Uint8List bytes) {
    final text = utf8.decode(bytes);
    final m = jsonDecode(text);
    if (m is! Map<String, Object?> || m.length != 6) {
      throw const FormatException('members');
    }
    // Exactly one text for one document: canonical, no member twice.
    if (canonicalJson(m) != text) throw const FormatException('form');
    String one(String name) => switch (m[name]) {
      final String s when s.isNotEmpty => s,
      _ => throw const FormatException('member'),
    };
    List<String> many(String name) => switch (m[name]) {
      final List<Object?> l when l.every((e) => e is String) => l.cast(),
      _ => throw const FormatException('member'),
    };
    return _Payload(
      one('cell'),
      one('env'),
      _whole(one('number')),
      many('versions'),
      many('methods'),
      [for (final k in many('keys')) _key(k)],
    );
  }

  static ApplicationKey _key(String text) {
    final w = text.split(' ');
    if (w.length != 4 || w[0].isEmpty || w[1].isEmpty) {
      throw const FormatException('key');
    }
    final public = _decode(w[2]);
    if (!isP256PublicKey(public)) throw const FormatException('point');
    return ApplicationKey(w[0], w[1], public, _whole(w[3]));
  }

  static final _digits = RegExp(r'^(0|[1-9][0-9]{0,17})$');

  static int _whole(String s) =>
      _digits.hasMatch(s) ? int.parse(s) : throw const FormatException('int');

  final String application;
  final String environment;
  final int number;
  final List<String> versions;
  final List<String> methods;
  final List<ApplicationKey> keys;
}

/// The payload of [text], a compact JWS of [type] that one of [roots] signed
/// with ES256 and the low form of s.
///
/// Throws [KeyDocumentRefused].
Uint8List openSigned(
  String text, {
  required String type,
  required Map<String, Uint8List> roots,
}) {
  Never refuse(KeyDocumentFault f) => throw KeyDocumentRefused(f);
  if (text.length > KeyDocument.maxLength) refuse(KeyDocumentFault.form);
  final parts = text.split('.');
  if (parts.length != 3) refuse(KeyDocumentFault.form);
  final Object? header;
  final Uint8List payload;
  final Uint8List signature;
  try {
    header = jsonDecode(utf8.decode(_decode(parts[0])));
    payload = _decode(parts[1]);
    signature = _decode(parts[2]);
  } on FormatException {
    refuse(KeyDocumentFault.form);
  }
  if (header is! Map<String, Object?> ||
      header.length != 3 ||
      header['alg'] != 'ES256' ||
      header['typ'] != type) {
    refuse(KeyDocumentFault.form);
  }
  final root = roots[header['kid']];
  final signed = ascii.encode('${parts[0]}.${parts[1]}');
  if (root == null ||
      !hasLowS(signature) ||
      !p256Verify(root, signed, signature)) {
    refuse(KeyDocumentFault.signature);
  }
  return payload;
}

final _base64url = RegExp(r'^[A-Za-z0-9_-]*$');

/// Unpadded base64url, in its one form.
Uint8List _decode(String s) {
  if (!_base64url.hasMatch(s)) throw const FormatException('base64url');
  final out = base64Url.decode(base64Url.normalize(s));
  if (base64Url.encode(out).replaceAll('=', '') != s) {
    throw const FormatException('base64url');
  }
  return out;
}
