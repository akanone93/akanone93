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
import 'package:plux_flutter/src/sealed/application_session.dart';
import 'package:plux_flutter/src/sealed/hpke.dart';
import 'package:plux_flutter/src/sealed/key_document.dart';
import 'package:plux_flutter/src/sealed/permitted_releases.dart';
import 'package:plux_flutter/src/sealed/phone_hints.dart';
import 'package:plux_flutter/src/sealed/request_key.dart';
import 'package:plux_flutter/src/sealed/sealed_call.dart';
import 'package:plux_flutter/src/secure/secret_input.dart';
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
    this.requestKey,
    this._secrets,
    SecretStore? sessionSecrets,
    this._aead = const DartAead(),
    this._encapsulation = const PlatformEncapsulation(),
    this._client = http.Client.new,
    this._hints = readPhoneHints,
    DateTime Function() clock = DateTime.now,
    Random? random,
  }) : _clock = clock,
       _random = random ?? Random.secure(),
       _roots = security.check(),
       session = switch (security.session) {
         final config? => ApplicationSession(
           config,
           sessionSecrets,
           'application-session.${_safe(security.application)}.${_safe(security.environment)}'
               .toLowerCase(),
           clock,
         ),
         null => null,
       };

  final Future<Map<String, String>> Function(Set<PluxPhoneHint> asked) _hints;

  /// The host's configuration.
  final PluxApplicationSecurity security;

  /// The version of the host app that a call names.
  final String appVersion;

  /// The key that signs each pass, or null when the host does not ask for
  /// one (SEC-110).
  final RequestKey? requestKey;

  /// The user's session with the application, or null when the host names
  /// none (SEC-111).
  final ApplicationSession? session;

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
  Future<ApplicationUser>? _renewing;

  /// How the last call went out, with which a secret's key can be fetched.
  ({GatewayRequest request, GatewaySend send})? _last;

  /// How far the application's clock is ahead of the phone's.
  var _ahead = Duration.zero;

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
    _last = (request: r.withContent(Uint8List(0)), send: send);
    final session = this.session;
    if (session == null) {
      if (call.withSession) throw _noSession(r);
      return _exchange(r, call, send);
    }
    await session.restore();
    final config = session.config;
    if (call.name == config.renew) {
      throw const DataFailure.unavailable(
        'only the runtime renews the session with the application',
      );
    }
    if (call.name == config.end) return _end(r, call, send, session);
    if (call.withSession) await _ready(r, send, session);
    final used = session.token;
    DataResponse answer;
    try {
      answer = await _exchange(r, call, send);
    } on DataFailure catch (f) {
      if (!call.withSession || !config.endedCodes.contains(f.errorCode)) {
        rethrow;
      }
      // The application did nothing with a call whose token it refused.
      if (session.token == used) await _renew(r, send, session);
      if (session.token == null) throw _noSession(r);
      answer = await _exchange(r, call, send);
    }
    if (!config.start.contains(call.name)) return answer;
    final (:rest, :user) = await session.take(answer.json, start: true);
    return DataResponse(
      answer.status,
      rest,
      answer.bytes,
      user: session.token == used ? null : user,
    );
  }

  /// Refuses a release that holds a plugin the application does not permit
  /// (SEC-036). [plugins] are the hashes of the bundles by plugin key. The
  /// list is fetched for each new release, so that a held one never hides a
  /// newer.
  ///
  /// Throws [PluxException].
  Future<void> permit(Map<String, String> plugins, GatewaySend send) async {
    final where = security.permittedReleases;
    if (where == null || plugins.isEmpty) return;
    Never refuse(String what) =>
        throw PluxException(PluxErrorCode.releaseNotPermitted, what);
    final GatewayReply reply;
    try {
      reply = await _send(
        GatewayRequest(
          upstream: where.upstream,
          operation: '',
          method: 'GET',
          path: where.path,
          headers: const {'accept': 'application/jose'},
          body: null,
          maxRequestBytes: 0,
          maxResponseBytes: KeyDocument.maxLength,
          timeout: const Duration(seconds: 20),
        ),
        send,
      );
    } on DataFailure catch (f) {
      refuse('the list of permitted releases cannot be had: ${f.code.code}');
    }
    if (reply.status != 200) {
      refuse('the list of permitted releases was answered ${reply.status}');
    }
    final name = secretName.replaceFirst('keys', 'releases');
    var last = 0;
    try {
      last = int.tryParse(await _secrets?.read(name) ?? '') ?? 0;
    } on Object {
      // Without the secret the list's own end still bounds its age.
    }
    final PermittedReleases list;
    try {
      list = PermittedReleases.read(
        ascii.decode(reply.body).trim(),
        label: security.label,
        application: security.application,
        environment: security.environment,
        roots: _roots,
        lastNumber: last,
        now: _clock(),
      );
    } on FormatException {
      refuse('the list of permitted releases is refused: form');
    } on KeyDocumentRefused catch (e) {
      refuse('the list of permitted releases is refused: ${e.fault.name}');
    }
    if (list.number > last) {
      try {
        await _secrets?.write(name, '${list.number}');
      } on Object {
        // As above.
      }
    }
    for (final MapEntry(:key, :value) in plugins.entries) {
      if (!list.permits(key, value)) {
        refuse('the application does not permit this release of $key');
      }
    }
  }

  /// Whom a secret is sealed to that a person types now (SEC-112). Its
  /// one-time number came with a call, so the key document is there or can
  /// be fetched the same way.
  ///
  /// Throws [DataFailure].
  Future<SecretReceiver> secretReceiver() async {
    final signer = requestKey;
    if (signer == null) {
      throw const DataFailure(
        ActionErrorKind.permission,
        PluxErrorCode.applicationSecurityMissing,
        'PluxConfig.application asks for no request key',
      );
    }
    if (!_restored) await _restore();
    var key = _document?.key(KeyDocument.pin, _clock());
    if (key == null) {
      if (_last case (:final request, :final send)) {
        final document = await _keys(request, send, afresh: true);
        key = document.key(KeyDocument.pin, _clock());
      }
    }
    if (key == null) {
      throw DataFailure(
        ActionErrorKind.permission,
        PluxErrorCode.keyDocumentRefused,
        'the key document of ${security.application} has no key for a secret',
      );
    }
    await signer.get();
    return SecretReceiver(
      label: security.label,
      application: security.application,
      environment: security.environment,
      keyId: key.id,
      public: key.public,
      requestKeyAlias: signer.alias,
      time: _clock().add(_ahead),
    );
  }

  /// What a page may know of the session that the last run left.
  Future<ApplicationUser> user() async {
    await session?.restore();
    return session?.user ?? ApplicationUser.none;
  }

  /// Fails without a session, and renews one that is about to end.
  Future<void> _ready(
    GatewayRequest r,
    GatewaySend send,
    ApplicationSession session,
  ) async {
    if (session.token == null) throw _noSession(r);
    if (session.due) await _renew(r, send, session);
    // The user signed out while it was renewed.
    if (session.token == null) throw _noSession(r);
  }

  Future<ApplicationUser> _renew(
    GatewayRequest r,
    GatewaySend send,
    ApplicationSession session,
  ) => _renewing ??= _renewOnce(
    r,
    send,
    session,
  ).whenComplete(() => _renewing = null);

  Future<ApplicationUser> _renewOnce(
    GatewayRequest r,
    GatewaySend send,
    ApplicationSession session,
  ) async {
    final call = r.application!;
    final before = session.token;
    final DataResponse answer;
    try {
      answer = await _exchange(
        r.withContent(utf8.encode('{}')),
        ApplicationCall(
          name: session.config.renew,
          sealed: call.sealed,
          language: call.language,
          plugin: call.plugin,
          digest: call.digest,
          withSession: true,
        ),
        send,
      );
    } on DataFailure catch (f) {
      if (f.status != refusedStatus || session.token != before) rethrow;
      // The application ended the session: the user signs in again.
      throw _noSession(r, user: await session.end());
    }
    // The user signed out, or another one in, while the call was on its way.
    if (session.token != before) return session.user;
    return (await session.take(answer.json, start: false)).user;
  }

  /// Ends the session here whatever the application answers: a user who
  /// signs out is signed out, also without a network.
  Future<DataResponse> _end(
    GatewayRequest r,
    ApplicationCall call,
    GatewaySend send,
    ApplicationSession session,
  ) async {
    try {
      final answer = await _exchange(r, call, send);
      return DataResponse(
        answer.status,
        answer.json,
        answer.bytes,
        user: await session.end(),
      );
    } on DataFailure catch (f) {
      throw f.withUser(await session.end());
    }
  }

  static DataFailure _noSession(GatewayRequest r, {ApplicationUser? user}) =>
      DataFailure(
        ActionErrorKind.http,
        PluxErrorCode.dataUnauthorised,
        '${r.upstream} needs a session with the application',
        status: 401,
        user: user,
      );

  Future<DataResponse> _exchange(
    GatewayRequest r,
    ApplicationCall call,
    GatewaySend send,
  ) async {
    final content = r.body ?? Uint8List(0);
    if (!call.sealed) {
      final inner = (await _content(call, content)).write();
      return _direct(r, await send(r.passedOn(inner)));
    }
    var afresh = false;
    var timed = false;
    while (true) {
      final sealed = await _seal(r, call, content, send, afresh: afresh);
      final reply = await _send(r.passedOn(sealed.bytes), send);
      // The application had not opened the call, so it is sealed anew, with
      // a new pass, to the key of the newest document; once.
      if (reply.status == keyUnknownStatus && !afresh) {
        afresh = true;
        continue;
      }
      try {
        return _open(r, reply, sealed.opener);
      } on _WrongTime catch (e) {
        if (timed) throw e.failure;
        timed = true;
      }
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
      content: await _content(call, content),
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
    if (call.withSession) {
      final session = this.session;
      if (session == null) throw _noSession(r);
      await session.restore();
      await _ready(r.asCall(call), send, session);
    }
    if (!call.sealed) {
      return (body: (await _content(call, content)).write(), opener: null);
    }
    final sealed = await _seal(r, call, content, send, afresh: afresh);
    return (body: sealed.bytes, opener: sealed.opener);
  }

  Future<CallContent> _content(ApplicationCall call, Uint8List content) async =>
      CallContent(
        pass: await _pass(call, content),
        language: call.language,
        plugin: call.plugin,
        digest: call.digest,
        appVersion: appVersion,
        content: content,
      );

  Future<Uint8List> _pass(ApplicationCall call, Uint8List content) async {
    final members = {
      'op': call.name,
      'bh': _base64url(sha256.convert(content).bytes),
      'iat': _instant(_clock().add(_ahead)),
      'nonce': _base64url([for (var i = 0; i < 16; i++) _random.nextInt(256)]),
      if (call.withSession) 'token': ?session?.token,
      if (security.hints.isNotEmpty) 'hints': await _hints(security.hints),
    };
    final by = requestKey;
    if (by == null) return utf8.encode(canonicalJson(members));
    final (:signature, :key) = await by.sign(
      utf8.encode('${security.label} pass 1\u0000${canonicalJson(members)}'),
    );
    return utf8.encode(
      canonicalJson({
        ...members,
        'sig': _base64url(signature),
        'key': _base64url([4, ...key.x, ...key.y]),
      }),
    );
  }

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
    if (answer.refused) {
      final refusal = _refusal(r, answer.content);
      if (_learnTime(answer.content)) throw _WrongTime(refusal);
      throw refusal;
    }
    return DataResponse(200, _json(r, answer.content), reply.body.length);
  }

  /// Follows the `time` of a refusal, which the application names only when
  /// it refused the pass for its time. Only a sealed answer counts: a direct
  /// one could be the gateway's, which would date a pass ahead.
  bool _learnTime(Uint8List refusal) {
    Object? m;
    try {
      m = jsonDecode(utf8.decode(refusal));
    } on FormatException {
      return false;
    }
    final text = m is Map<String, Object?> ? m['time'] : null;
    final time = text is String ? DateTime.tryParse(text) : null;
    if (time == null) return false;
    final ahead = time.difference(_clock());
    if ((ahead - _ahead).abs() <= const Duration(seconds: 1)) return false;
    _ahead = ahead;
    return true;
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

/// The application refused a call for its time, and the runtime has learnt
/// the right one.
final class _WrongTime implements Exception {
  const _WrongTime(this.failure);
  final DataFailure failure;
}
