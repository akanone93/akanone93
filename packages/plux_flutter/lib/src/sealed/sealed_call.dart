// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// The form of a direct and of a sealed call, of its answer and of the
/// messages of a sealed stream (SEC-033, ADR-0150). The form is held to
/// `schema/testdata/sealed/vectors.json`, which the application's side uses
/// too.
library;

import 'dart:convert';
import 'dart:typed_data';

import 'package:crypto/crypto.dart';
import 'package:plux_flutter/src/sealed/hpke.dart';
import 'package:plux_flutter/src/security/aead.dart';

/// The version of the form.
const int sealedVersion = 1;

/// The version and method as a key document names them.
const String sealedMethod = 'hpke-p256-hkdfsha256-aes256gcm';

const List<int> _steps = [256, 1024, 4096, 16384, 65536];

/// The size to which [length] bytes are padded.
int paddedLength(int length) {
  for (final step in _steps) {
    if (length <= step) return step;
  }
  return (length + 65535) ~/ 65536 * 65536;
}

void _field(BytesBuilder out, List<int> bytes) {
  out
    ..add((ByteData(4)..setUint32(0, bytes.length)).buffer.asUint8List())
    ..add(bytes);
}

Uint8List _bound(String application, String direction, [int? number]) {
  final out = BytesBuilder();
  _field(out, utf8.encode(application));
  _field(out, utf8.encode(direction));
  out.addByte(sealedVersion);
  if (number != null) {
    out.add((ByteData(8)..setUint64(0, number)).buffer.asUint8List());
  }
  return out.takeBytes();
}

/// The ID of an application's key: the first 8 bytes of its SHA-256.
Uint8List applicationKeyId(Uint8List public) =>
    Uint8List.fromList(sha256.convert(public).bytes.sublist(0, 8));

/// What a direct or sealed call holds. Never logged.
final class CallContent {
  /// Creates the content.
  const CallContent({
    required this.pass,
    required this.language,
    required this.plugin,
    required this.digest,
    required this.appVersion,
    required this.content,
  });

  /// The pass: operation, hash of [content], time and nonce.
  final Uint8List pass;

  /// The language of the page, a BCP 47 tag.
  final String language;

  /// The key of the plugin.
  final String plugin;

  /// The digest of the plugin's release, in hex.
  final String digest;

  /// The version of the host app.
  final String appVersion;

  /// The JSON of the parameters or of the operation's input.
  final Uint8List content;

  /// The fields, each after its length: the body of a direct call.
  Uint8List write() {
    final out = BytesBuilder();
    for (final f in [
      pass,
      utf8.encode(language),
      utf8.encode(plugin),
      utf8.encode(digest),
      utf8.encode(appVersion),
      content,
    ]) {
      _field(out, f);
    }
    return out.takeBytes();
  }

  @override
  String toString() => 'CallContent([redacted])';
}

/// An answer of the application.
final class ApplicationAnswer {
  /// Creates the answer.
  const ApplicationAnswer({required this.refused, required this.content});

  /// Whether the application refused the call.
  final bool refused;

  /// Its content.
  final Uint8List content;
}

/// A sealed call: the bytes to send, and what opens the answer.
final class SealedCall {
  const SealedCall._(this.bytes, this.opener);

  /// Seals [content] for [application] to its key [public].
  static Future<SealedCall> seal({
    required String label,
    required String application,
    required Uint8List public,
    required CallContent content,
    required Aead aead,
    Encapsulation encapsulation = const PlatformEncapsulation(),
  }) async {
    final context = await HpkeContext.create(
      public,
      utf8.encode('$label sealed call'),
      encapsulation: encapsulation,
    );
    final inner = content.write();
    final padded = Uint8List(paddedLength(inner.length))..setAll(0, inner);
    final sealed = context.seal(aead, _bound(application, 'call'), padded);
    final out = BytesBuilder(copy: false)
      ..addByte(sealedVersion)
      ..add(applicationKeyId(public))
      ..add(context.enc)
      ..add(sealed);
    return SealedCall._(
      out.takeBytes(),
      AnswerOpener(application, context.exporter),
    );
  }

  /// The call.
  final Uint8List bytes;

  /// Opens its answer.
  final AnswerOpener opener;
}

/// Opens the answer and the stream messages of one sealed call. It may cross
/// isolates; it is never logged.
final class AnswerOpener {
  /// Creates the opener over the call's [_exporter].
  const AnswerOpener(this._application, this._exporter);

  final String _application;
  final HpkeExporter _exporter;

  /// The answer in [bytes], or null when they are no answer to this call.
  ApplicationAnswer? open(Aead aead, Uint8List bytes) =>
      _open(aead, bytes, _bound(_application, 'answer'));

  /// Message [number], counted from 1, of the call's stream, or null when
  /// [bytes] are another message, of another stream or changed.
  ApplicationAnswer? openMessage(Aead aead, int number, Uint8List bytes) =>
      _open(aead, bytes, _bound(_application, 'message', number));

  ApplicationAnswer? _open(Aead aead, Uint8List bytes, Uint8List bound) {
    if (bytes.length < 1 + _steps.first + aeadTagLength ||
        bytes[0] != sealedVersion) {
      return null;
    }
    final secret = _exporter.export(bound, aeadKeyLength + aeadNonceLength);
    final plain = aead.open(
      Uint8List.sublistView(secret, 0, aeadKeyLength),
      Uint8List.sublistView(secret, aeadKeyLength),
      Uint8List.sublistView(bytes, 1),
      bound,
    );
    if (plain == null || plain.length < 5 || plain[0] > 1) return null;
    final length = ByteData.sublistView(plain).getUint32(1);
    final end = 5 + length;
    if (end > plain.length || plain.length != paddedLength(end)) return null;
    for (var i = end; i < plain.length; i++) {
      if (plain[i] != 0) return null;
    }
    return ApplicationAnswer(
      refused: plain[0] == 1,
      content: Uint8List.sublistView(plain, 5, end),
    );
  }

  @override
  String toString() => 'AnswerOpener([redacted])';
}
