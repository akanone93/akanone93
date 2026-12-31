// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// Sends direct and sealed calls (SEC-033, ADR-0150). It runs on the sync
/// isolate, which holds the device's keys, so that neither sealing nor
/// opening costs the UI isolate a frame (L-7).
library;

import 'dart:async';
import 'dart:convert';
import 'dart:math';
import 'dart:typed_data';

import 'package:crypto/crypto.dart' show sha256;
import 'package:http/http.dart' as http;
import 'package:plux_flutter/src/actions/action_error.dart';
import 'package:plux_flutter/src/data/failure.dart';
import 'package:plux_flutter/src/data/gateway.dart';
import 'package:plux_flutter/src/data/transport.dart';
import 'package:plux_flutter/src/errors/plux_exception.dart';
import 'package:plux_flutter/src/sealed/application_security.dart';
import 'package:plux_flutter/src/sealed/hpke.dart';
import 'package:plux_flutter/src/sealed/key_document.dart';
import 'package:plux_flutter/src/sealed/sealed_call.dart';
import 'package:plux_flutter/src/security/aead.dart';
import 'package:plux_flutter/src/store/kv_store.dart' show SecretStore;
import 'package:plux_flutter/src/sync/api_client.dart' show GatewayReply;
import 'package:plux_flutter/src/verify/jcs.dart';

/// The content type of a direct or sealed call and of a sealed answer.
const String callContentType = 'application/vnd.plux.call';

/// The status with which an application says that it does not have the key
/// to which a call was sealed. It has done nothing with the call.
const int keyUnknownStatus = 421;

/// The status of a refusal of the application in a direct call. In a sealed
/// one the refusal is inside the seal.
const int refusedStatus = 422;

/// Sends one request through the gateway.
typedef GatewaySend = Future<GatewayReply> Function(GatewayRequest request);

/// The calls of the application behind the gateway.
final class ApplicationCalls {
  /// Creates the calls.
  ///
  /// Throws [PluxException] when [security] is wrong.
  ApplicationCalls({
    required this.security,
    required this.appVersion,
    this._secrets,
    this._aead = const DartAead(),
    this._encapsulation = const PlatformEncapsulation(),
    this._client = http.Client.new,
    this._clock = DateTime.now,
    Random? random,
  }) : _random = random ?? Random.secure(),
       _roots = security.check();

  /// The host's configuration.
  final PluxApplicationSecurity security;

  /// The version of the host app that a call names.
  final String appVersion;

  final SecretStore? _secrets;
  final Aead _aead;
  final Encapsulation _encapsulation;
  final http.Client Function() _client;
  final DateTime Function() _clock;
  final Random _random;
  final Map<String, Uint8List> _roots;

  KeyDocument? _document;
  Future<KeyDocument>? _fetching;
  var _highest = 0;
  var _restored = false;

  /// The secret that holds the last key document.
  String get secretName =>
      'application-keys.${_safe(security.application)}.${_safe(security.environment)}'
          .toLowerCase();

  static String _safe(String s) => s.replaceAll(RegExp('[^A-Za-z0-9._-]'), '_');

  /// Sends [r], whose body is the content, and reads the answer.
  ///
  /// Throws [DataFailure].
  Future<DataResponse> call(GatewayRequest r, GatewaySend send) async {
    final call = r.application!;
    final content = r.body ?? Uint8List(0);
    if (!call.sealed) {
      final inner = _content(call, content).write();
      return _direct(r, await send(r.passedOn(inner)));
    }
    for (var again = false; ; again = true) {
      final sealed = await _seal(r, call, content, send, afresh: again);
      final reply = await _send(r.passedOn(sealed.bytes), send);
      // The application had not opened the call, so it is sealed anew, with
      // a new pass, to the key of the newest document; once.
      if (reply.status == keyUnknownStatus && !again) continue;
      return _open(r, reply, sealed.opener);
    }
  }

  Future<SealedCall> _seal(
    GatewayRequest r,
    ApplicationCall call,
    Uint8List content,
    GatewaySend send, {
    required bool afresh,
  }) async {
    final document = await _keys(r, send, afresh: afresh);
    return SealedCall.seal(
      label: security.label,
      application: security.application,
      public: document.key(KeyDocument.channel, _clock())!.public,
      content: _content(call, content),
      aead: _aead,
      encapsulation: _encapsulation,
    );
  }

  /// The body that opens the stream [call] with [content], and what opens
  /// its messages when it is sealed. [r] says how the key document is
  /// fetched.
  Future<({Uint8List body, AnswerOpener? opener})> stream(
    GatewayRequest r,
    ApplicationCall call,
    Uint8List content,
    GatewaySend send, {
    required bool afresh,
  }) async {
    if (!call.sealed) {
      return (body: _content(call, content).write(), opener: null);
    }
    final sealed = await _seal(r, call, content, send, afresh: afresh);
    return (body: sealed.bytes, opener: sealed.opener);
  }

  CallContent _content(ApplicationCall call, Uint8List content) => CallContent(
    pass: _pass(call.name, content),
    language: call.language,
    plugin: call.plugin,
    digest: call.digest,
    appVersion: appVersion,
    content: content,
  );

  Uint8List _pass(String operation, Uint8List content) => utf8.encode(
    canonicalJson({
      'op': operation,
      'bh': _base64url(sha256.convert(content).bytes),
      'iat': _instant(_clock()),
      'nonce': _base64url([for (var i = 0; i < 16; i++) _random.nextInt(256)]),
    }),
  );

  static String _base64url(List<int> b) =>
      base64Url.encode(b).replaceAll('=', '');

  /// RFC 3339 in UTC with exactly three digits of a second.
  static String _instant(DateTime t) => DateTime.fromMillisecondsSinceEpoch(
    t.millisecondsSinceEpoch,
    isUtc: true,
  ).toIso8601String();

  DataResponse _direct(GatewayRequest r, GatewayReply reply) {
    final ok = reply.status >= 200 && reply.status < 300;
    if (reply.body.length > r.maxResponseBytes) throw _tooLarge(r);
    if (reply.status == refusedStatus) throw _refusal(r, reply.body);
    return DataResponse(
      reply.status,
      ok ? _json(r, reply.body) : null,
      reply.body.length,
    );
  }

  DataResponse _open(
    GatewayRequest r,
    GatewayReply reply,
    AnswerOpener opener,
  ) {
    if (reply.status < 200 || reply.status >= 300) {
      return DataResponse(reply.status, null, reply.body.length);
    }
    if (reply.body.length > paddedLength(r.maxResponseBytes + 5) + 17) {
      throw _tooLarge(r);
    }
    final answer = opener.open(_aead, reply.body);
    if (answer == null) {
      throw DataFailure(
        ActionErrorKind.permission,
        PluxErrorCode.applicationAnswerRefused,
        'the answer of ${r.upstream} is not the application\'s answer to '
        'this call',
      );
    }
    if (answer.content.length > r.maxResponseBytes) throw _tooLarge(r);
    if (answer.refused) throw _refusal(r, answer.content);
    return DataResponse(200, _json(r, answer.content), reply.body.length);
  }

  static DataFailure _tooLarge(GatewayRequest r) => DataFailure(
    ActionErrorKind.validation,
    PluxErrorCode.dataSizeExceeded,
    'the response of ${r.upstream} exceeds data.responseSize = '
    '${r.maxResponseBytes} bytes',
  );

  static Object? _json(GatewayRequest r, Uint8List bytes) {
    if (bytes.isEmpty) return null;
    try {
      return jsonDecode(utf8.decode(bytes));
    } on FormatException {
      throw DataFailure.mapping('the response of ${r.upstream} is not JSON');
    }
  }

  /// A refusal of the application: `code`, and optionally `messageKey` and
  /// `params`, which a page reads from its error as those of a function.
  static DataFailure _refusal(GatewayRequest r, Uint8List bytes) {
    Object? m;
    try {
      m = jsonDecode(utf8.decode(bytes));
    } on FormatException {
      m = null;
    }
    final (code, key, params) = m is Map<String, Object?>
        ? (m['code'], m['messageKey'], m['params'])
        : (null, null, null);
    return DataFailure(
      ActionErrorKind.http,
      PluxErrorCode.dataHttpError,
      'the application refused the call of ${r.upstream}',
      status: refusedStatus,
      errorCode: code is String ? code : null,
      messageKey: key is String ? key : null,
      params: params is Map<String, Object?> ? params : null,
    );
  }

  /// The document whose key seals the next call.
  Future<KeyDocument> _keys(
    GatewayRequest r,
    GatewaySend send, {
    required bool afresh,
  }) async {
    if (!_restored) await _restore();
    final held = _document;
    if (!afresh &&
        held != null &&
        held.key(KeyDocument.channel, _clock()) != null) {
      return held;
    }
    return _fetching ??= _fetch(r, send).whenComplete(() => _fetching = null);
  }

  Future<void> _restore() async {
    String? text;
    try {
      text = await _secrets?.read(secretName);
    } on Object {
      text = null;
    }
    if (_restored) return;
    _restored = true;
    final cut = text?.indexOf(' ') ?? -1;
    if (cut < 0) return;
    _highest = max(_highest, int.tryParse(text!.substring(0, cut)) ?? 0);
    try {
      _document = _read(text.substring(cut + 1));
    } on KeyDocumentRefused {
      // It has ended, or the host app has other roots: a new one is fetched.
    }
  }

  KeyDocument _read(String text) => KeyDocument.read(
    text,
    label: security.label,
    application: security.application,
    environment: security.environment,
    roots: _roots,
    lastNumber: _highest,
    now: _clock(),
  );

  Future<KeyDocument> _fetch(GatewayRequest r, GatewaySend send) async {
    final reply = await _send(r.keys(security.keysPath), send);
    if (reply.status != 200) {
      throw DataFailure(
        ActionErrorKind.network,
        PluxErrorCode.dataNetworkFailed,
        'the key document of ${r.upstream} was answered with ${reply.status}',
      );
    }
    final KeyDocument document;
    final String text;
    try {
      text = ascii.decode(reply.body).trim();
      document = _read(text);
    } on FormatException {
      throw _documentRefused(r, KeyDocumentFault.form);
    } on KeyDocumentRefused catch (e) {
      throw _documentRefused(r, e.fault);
    }
    _document = document;
    _highest = document.number;
    try {
      await _secrets?.write(secretName, '${document.number} $text');
    } on Object {
      // Kept for this run; the next one fetches the document again.
    }
    return document;
  }

  static DataFailure _documentRefused(GatewayRequest r, KeyDocumentFault f) =>
      DataFailure(
        ActionErrorKind.permission,
        PluxErrorCode.keyDocumentRefused,
        'the key document of ${r.upstream} is refused: ${f.name}',
      );

  /// Sends [r] through the gateway, and the same bytes to the second address
  /// when the gateway does not answer. The gateway's decisions about the
  /// device are not evaded: a refusal is the answer.
  Future<GatewayReply> _send(GatewayRequest r, GatewaySend send) async {
    final second = security.secondAddress;
    if (second == null) return send(r);
    try {
      return await send(r).timeout(r.timeout ~/ 2);
    } on TimeoutException {
      return _sendTo(second, r);
    } on DataFailure catch (f) {
      if (f.kind != ActionErrorKind.network &&
          f.kind != ActionErrorKind.timeout) {
        rethrow;
      }
      return _sendTo(second, r);
    }
  }

  Future<GatewayReply> _sendTo(Uri second, GatewayRequest r) async {
    final client = _client();
    try {
      final base = second.path.endsWith('/') ? second.path : '${second.path}/';
      final request =
          http.Request(
              r.method,
              second.replace(path: '$base${r.path.substring(1)}'),
            )
            ..followRedirects = false
            ..headers.addAll(r.headers);
      if (r.body case final body?) request.bodyBytes = body;
      final response = await client.send(request);
      final most = paddedLength(r.maxResponseBytes + 5) + 17;
      final out = BytesBuilder(copy: false);
      await for (final chunk in response.stream) {
        out.add(chunk);
        if (out.length > most) throw _tooLarge(r);
      }
      return GatewayReply(
        status: response.statusCode,
        headers: response.headers,
        body: out.takeBytes(),
      );
    } on DataFailure {
      rethrow;
    } on Object {
      throw DataFailure(
        ActionErrorKind.network,
        PluxErrorCode.dataNetworkFailed,
        'neither the gateway nor the second address of ${r.upstream} answered',
      );
    } finally {
      client.close();
    }
  }
}
