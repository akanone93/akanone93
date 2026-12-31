// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// The device's requests to the Plux gateway (SEC-026, SEC-030, SEC-032,
/// ADR-0056), made on the sync isolate, which holds the device's token and
/// DPoP key (L-6): the gateway call itself, the exchange of the host's user
/// token, and the challenge of a transaction.
///
/// Every call carries the device's access token and a DPoP proof. The user
/// token the exchange returns is scoped to one upstream, kept in memory
/// only until shortly before it expires, and never logged or written to
/// disk; a different host token replaces it at once.
///
/// The agent also holds the device's `live` configuration values (DAT-094),
/// in memory only: every call names their version, a newer epoch on a
/// response refreshes them in the background (DAT-095), and a call the
/// server refuses because a `strict` value changed (DAT-096) is repeated
/// once with the same request, idempotency key included, after a refresh.
library;

import 'dart:async';
import 'dart:convert';
import 'dart:typed_data';

import 'package:crypto/crypto.dart';
import 'package:plux_flutter/src/actions/action_error.dart';
import 'package:plux_flutter/src/data/failure.dart';
import 'package:plux_flutter/src/data/gateway.dart';
import 'package:plux_flutter/src/data/live_config.dart';
import 'package:plux_flutter/src/data/transport.dart';
import 'package:plux_flutter/src/errors/plux_exception.dart';
import 'package:plux_flutter/src/sealed/application_calls.dart';
import 'package:plux_flutter/src/sealed/key_document.dart';
import 'package:plux_flutter/src/security/app_approval.dart';
import 'package:plux_flutter/src/security/sca.dart';
import 'package:plux_flutter/src/sync/api_client.dart';
import 'package:plux_flutter/src/sync/device_auth.dart';
import 'package:plux_flutter/src/sync/live_config.dart';

/// The audience of the user token a server function receives (SEC-026).
String functionAudience(String function) => 'function:$function';

/// The audience of the user token an SMS is sent with (CHN-027).
const String messagingAudience = 'plux:messaging';

/// The audience of the user token that shows and answers what waits for the
/// user in the app (USSD-028). Its exchange tells the server who is signed in.
const String approvalAudience = 'plux:approval';

/// Sends the gateway calls of one device.
///
/// Failures are [DataFailure]s, which cross the isolate boundary as they
/// are; they carry registered codes and never the server's text or a
/// request's content (SCH-012).
final class GatewayAgent {
  /// Creates the agent over the device's [auth] and the [api] client.
  GatewayAgent({
    required this.api,
    required this.auth,
    this.applications,
    DateTime Function()? clock,
  }) : _clock = clock ?? DateTime.now {
    live = LiveConfig(_fetchLive);
  }

  /// The API client.
  final PluxApiClient api;

  /// The device's standing with the server.
  final DeviceAuth auth;

  /// Direct and sealed calls; null when the host names no application.
  final ApplicationCalls? applications;

  /// The `live` configuration values, in memory only (DAT-094).
  late final LiveConfig live;

  final DateTime Function() _clock;
  final Map<String, _Exchanged> _users = {};

  /// Sends [r] through the gateway and completes with the upstream's
  /// status and decoded JSON body.
  ///
  /// A token the server no longer accepts is replaced once and the call
  /// repeated: the server refuses a stale token before it looks at a
  /// transaction's challenge, so the challenge is not spent. So is a call
  /// that names a `live` configuration version a `strict` value has
  /// outlived: the values are refreshed and the call repeated once, as it
  /// was (DAT-096); if the repeat is refused too, the failure is reported.
  Future<DataResponse> call(GatewayRequest r) => _call(r).timeout(
    r.timeout,
    onTimeout: () => throw DataFailure(
      ActionErrorKind.timeout,
      PluxErrorCode.dataRequestTimeout,
      'the call of ${r.upstream} took longer than '
      '${r.timeout.inMilliseconds} ms (data.requestTimeout)',
    ),
  );

  /// Authenticates [r] for the gateway's HTTP route (SEC-030): a token and
  /// a proof of this one request, and the exchanged user token. The caller
  /// opens the connection. A token the server no longer accepts shows when
  /// the connection is refused with a 401, and the next route is made with
  /// a replaced token.
  Future<GatewayRoute> route(GatewayRouteRequest r) async {
    if (r.application case final call?) return _applicationRoute(r, call);
    final token = await _token();
    final user = r.userToken;
    final userToken = user == null
        ? null
        : await _userToken(token, r.upstream, user);
    final c = r.confirmation;
    final (:url, :headers) = await api.gatewayRoute(
      token: token,
      upstream: r.upstream,
      method: r.method,
      pathAndQuery: r.path,
      operation: r.operation,
      plugin: r.plugin,
      userToken: userToken,
      challengeId: c?.challengeId ?? '',
      signature: c?.signature,
    );
    return GatewayRoute(url, headers);
  }

  /// The route of a direct or sealed stream (SEC-033): a POST whose body is
  /// the call, with nothing of it beside the body.
  Future<GatewayRoute> _applicationRoute(
    GatewayRouteRequest r,
    ApplicationCall call,
  ) async {
    final (:body, :opener) = await _applications(r.upstream).stream(
      GatewayRequest(
        upstream: r.upstream,
        operation: '',
        method: 'GET',
        path: '/',
        headers: const {},
        body: null,
        maxRequestBytes: KeyDocument.maxLength,
        maxResponseBytes: KeyDocument.maxLength,
        timeout: const Duration(seconds: 10),
      ),
      call,
      r.content ?? Uint8List(0),
      _send,
      afresh: r.afresh,
    );
    final (:url, :headers) = await api.gatewayRoute(
      token: await _token(),
      upstream: r.upstream,
      method: 'POST',
      pathAndQuery: '/',
    );
    return GatewayRoute(
      url,
      {...headers, 'content-type': callContentType},
      body: body,
      opener: opener,
    );
  }

  /// Refuses a release that the application behind the gateway does not
  /// permit (SEC-036).
  ///
  /// Throws [PluxException].
  Future<void> permit(Map<String, String> plugins) async =>
      await applications?.permit(plugins, _send);

  Future<DataResponse> _call(GatewayRequest r) async {
    if (r.application == null) return _decode(r, await _send(r));
    return _applications(r.upstream).call(r, _send);
  }

  ApplicationCalls _applications(String upstream) =>
      applications ??
      (throw DataFailure(
        ActionErrorKind.custom,
        PluxErrorCode.applicationSecurityMissing,
        '$upstream is called directly or sealed, and the host sets no '
        'PluxConfig.application',
      ));

  Future<GatewayReply> _send(GatewayRequest r) async {
    var reauthenticated = false;
    var refreshed = false;
    while (true) {
      final token = await _token();
      final user = r.userToken;
      final userToken = user == null
          ? null
          : await _userToken(token, r.upstream, user);
      final GatewayReply reply;
      try {
        reply = await api.gatewayCall(
          token: token,
          upstream: r.upstream,
          operation: r.operation,
          method: r.method,
          path: r.path,
          headers: r.headers,
          body: r.body,
          plugin: r.plugin,
          userToken: userToken,
          challengeId:
              r.confirmation?.challengeId ?? r.content?.challengeId ?? '',
          signature: r.confirmation?.signature ?? r.content?.signature,
          shown: r.content?.shown,
          configVersion: live.version,
          onHeaders: live.noteHeaders,
        );
      } on ApiError catch (e) {
        if (!reauthenticated &&
            e.plxCode == null &&
            e.code == 'unauthenticated') {
          reauthenticated = true;
          auth.forgetToken(token);
          continue;
        }
        if (!refreshed && e.plxCode == PluxErrorCode.liveConfigStale.code) {
          refreshed = true;
          await live.refresh(afresh: true);
          continue;
        }
        throw _refused(e, 'the call of ${r.upstream}');
      }
      return reply;
    }
  }

  /// Fetches the `live` values for [LiveConfig]; a token the server no
  /// longer accepts is replaced once. A failure to reach the server is the
  /// code of unavailable configuration (DAT-097).
  Future<LiveConfigSnapshot> _fetchLive() async {
    for (var attempt = 0; ; attempt++) {
      DeviceToken? token;
      try {
        return await api.getLiveConfig(
          token = await _token(),
          appId: auth.appId,
          environment: auth.environment,
        );
      } on ApiError catch (e) {
        if (attempt == 0 && e.plxCode == null && e.code == 'unauthenticated') {
          auth.forgetToken(token);
          continue;
        }
        throw _unavailable(_refused(e, 'the live configuration'));
      } on DataFailure catch (f) {
        // The device token could not be had.
        throw _unavailable(f);
      }
    }
  }

  /// [f], or the code of unavailable configuration when [f] is a failure to
  /// reach the server (DAT-097).
  static DataFailure _unavailable(DataFailure f) =>
      f.kind != ActionErrorKind.network
      ? f
      : DataFailure(
          ActionErrorKind.network,
          PluxErrorCode.liveConfigUnavailable,
          'the live configuration could not be fetched: the Plux server did '
          'not answer',
        );

  DataResponse _decode(GatewayRequest r, GatewayReply reply) {
    final bytes = reply.body.length;
    if (bytes > r.maxResponseBytes) {
      throw DataFailure(
        ActionErrorKind.validation,
        PluxErrorCode.dataSizeExceeded,
        'the response of ${r.upstream} exceeds data.responseSize = '
        '${r.maxResponseBytes} bytes',
      );
    }
    final ok = reply.status >= 200 && reply.status < 300;
    if (!ok || bytes == 0) return DataResponse(reply.status, null, bytes);
    try {
      return DataResponse(
        reply.status,
        jsonDecode(utf8.decode(reply.body)),
        bytes,
      );
    } on FormatException {
      throw DataFailure.mapping('the response of ${r.upstream} is not JSON');
    }
  }

  /// The Plux user token for [upstream], exchanged from the host's
  /// [subject] token on first use and again when it is near its expiry or
  /// the host's token changed (SEC-026).
  Future<String> _userToken(
    DeviceToken token,
    String upstream,
    String subject,
  ) async {
    final held = _heldUserToken(upstream, subject);
    if (held != null) return held;
    _users.remove(upstream);
    try {
      final t = await api.exchangeUserToken(
        token: token,
        subjectToken: subject,
        audience: upstream,
        now: _clock(),
      );
      _users[upstream] = _Exchanged(_digest(subject), t);
      return t.value;
    } on ApiError catch (e) {
      throw _refused(e, 'the exchange of the user token');
    }
  }

  /// The user token held for [upstream] and the host's [subject] token, unless
  /// it is near its expiry.
  String? _heldUserToken(String upstream, String subject) {
    final held = _users[upstream];
    return held != null &&
            held.subject == _digest(subject) &&
            held.token.expiresAt
                .subtract(DeviceAuth.refreshMargin)
                .isAfter(_clock())
        ? held.token.value
        : null;
  }

  static String _digest(String subject) =>
      sha256.convert(utf8.encode(subject)).toString();

  /// The action that waits for the user of the host's [userToken] (USSD-028),
  /// or null. The host's token is exchanged only once the server says that the
  /// app asks for approvals and does not know who is signed in.
  Future<AppApproval?> waitingApproval(String userToken) async {
    final token = await _token();
    try {
      final device = await auth.deviceId();
      var reply = await api.appApproval(
        token: token,
        deviceId: device,
        userToken: _heldUserToken(approvalAudience, userToken) ?? '',
      );
      if (reply.asked && reply.userTokenRequired) {
        _users.remove(approvalAudience);
        reply = await api.appApproval(
          token: token,
          deviceId: device,
          userToken: await _userToken(token, approvalAudience, userToken),
        );
      }
      return reply.asked && !reply.userTokenRequired ? reply.approval : null;
    } on ApiError catch (e) {
      // A server of before USSD-028 has nothing that waits.
      if (e.code == 'unimplemented') return null;
      throw _refused(e, 'the action that waits');
    }
  }

  /// Answers the action [id] for the user of [userToken]: approved with
  /// [signature], declined without one (USSD-028).
  Future<void> answerApproval(
    String userToken,
    String id,
    Uint8List? signature,
  ) async {
    final token = await _token();
    try {
      await api.answerAppApproval(
        token: token,
        deviceId: await auth.deviceId(),
        userToken: await _userToken(token, approvalAudience, userToken),
        approvalId: id,
        signature: signature,
      );
    } on ApiError catch (e) {
      throw _refused(e, 'the answer to the action that waits');
    }
  }

  /// Makes the server forget who is signed in on the device, and forgets the
  /// user token for approvals (USSD-028).
  Future<void> endApprovals() async {
    _users.remove(approvalAudience);
    final token = await _token();
    try {
      await api.endAppApprovals(token: token, deviceId: await auth.deviceId());
    } on ApiError catch (e) {
      if (e.code == 'unimplemented') return;
      throw _refused(e, 'the sign-out');
    }
  }

  /// A challenge for the transaction [summaryJcs] of [dataSource] and
  /// [operation] (SEC-027).
  Future<TransactionChallenge> challenge({
    required String dataSource,
    required String operation,
    required Uint8List summaryJcs,
  }) async {
    final token = await _token();
    try {
      return await api.transactionChallenge(
        token: token,
        deviceId: await auth.deviceId(),
        dataSource: dataSource,
        operation: operation,
        summaryJcs: summaryJcs,
      );
    } on ApiError catch (e) {
      throw _refused(e, 'the transaction challenge of $dataSource');
    }
  }

  /// A challenge to confirm the invocation of [function] at [version] with
  /// [input] (FN-020, SEC-027). The input is hashed here, off the UI
  /// isolate, and the challenge is returned only if the summary the server
  /// bound it to names exactly that function, version and hash (SEC-028).
  Future<TransactionChallenge> invocationChallenge({
    required String function,
    required int version,
    required Uint8List input,
    required Uint8List summaryJcs,
  }) async {
    final token = await _token();
    final hash = Uint8List.fromList(sha256.convert(input).bytes);
    try {
      final challenge = await api.invocationChallenge(
        token: token,
        deviceId: await auth.deviceId(),
        function: function,
        version: version,
        inputSha256: hash,
        summaryJcs: summaryJcs,
      );
      try {
        checkInvocationSummary(challenge, function, version, hash);
      } on PluxException catch (e) {
        throw DataFailure(ActionErrorKind.permission, e.code, e.message);
      }
      return challenge;
    } on ApiError catch (e) {
      throw _refused(e, 'the confirmation challenge of function $function');
    }
  }

  /// Invokes the server-placed [function] at [version] (FN-020); [input] is
  /// UTF-8 JSON. A token the server no longer accepts is not retried here:
  /// the idempotency key makes a repeat by the action's retry policy safe.
  ///
  /// With [attest] the call carries platform evidence bound to the function,
  /// the version, the input and the request's proof (SEC-003, SEC-004), made
  /// here, off the UI isolate. [challengeId] and [signature] are the
  /// confirmed transaction of a function that declares `sca` (SEC-027).
  ///
  /// With the host's [userToken] the call carries the Plux user token
  /// exchanged for the audience `function:<name>` (SEC-026), kept and
  /// replaced as the gateway's are; without it, none.
  Future<FunctionInvokeReply> invokeFunction({
    required String function,
    required int version,
    required Uint8List input,
    required String idempotencyKey,
    String? userToken,
    bool attest = false,
    String challengeId = '',
    Uint8List? signature,
  }) async {
    final token = await _token();
    final exchanged = userToken == null
        ? null
        : await _userToken(token, functionAudience(function), userToken);
    try {
      return await api.invokeFunction(
        token: token,
        function: function,
        version: version,
        input: input,
        idempotencyKey: idempotencyKey,
        userToken: exchanged,
        challengeId: challengeId,
        signature: signature,
        evidence: attest ? auth.invocationEvidence : null,
      );
    } on ApiError catch (e) {
      throw _refused(e, 'the call of function $function');
    }
  }

  /// Sends a declared SMS template (CHN-027) with the Plux user token
  /// exchanged for [messagingAudience] from the host's [userToken].
  Future<void> sendSms({
    required String plugin,
    required int pluginVersion,
    required String template,
    required Uint8List params,
    required String to,
    required String locale,
    required String idempotencyKey,
    String? userToken,
  }) async {
    final token = await _token();
    final exchanged = userToken == null
        ? ''
        : await _userToken(token, messagingAudience, userToken);
    try {
      await api.sendSms(
        token: token,
        plugin: plugin,
        pluginVersion: pluginVersion,
        template: template,
        params: params,
        to: to,
        locale: locale,
        idempotencyKey: idempotencyKey,
        userToken: exchanged,
      );
    } on ApiError catch (e) {
      // The template's key is not secret; the number and parameters are
      // never part of a failure.
      throw _refused(e, 'the SMS of template $template');
    }
  }

  /// Whether the device has an SCA key registered with the server,
  /// registering it again with one when it has none.
  Future<bool> ensureEnrolled() async {
    try {
      return await auth.ensureSca();
    } on ApiError catch (e) {
      throw _refused(e, 'the registration with a transaction key');
    } on PluxException catch (e) {
      throw DataFailure(ActionErrorKind.custom, e.code, e.message);
    }
  }

  Future<DeviceToken> _token() async {
    try {
      return await auth.token();
    } on ApiError catch (e) {
      throw _refused(e, 'the device token');
    } on PluxException catch (e) {
      throw DataFailure(ActionErrorKind.custom, e.code, e.message);
    }
  }

  /// The data failure of the server's refusal [e]; a refusal for the
  /// assurance level or a revoked device also lowers the level the device
  /// shows at once, as a sync does (SEC-007).
  DataFailure _refused(ApiError e, String what) {
    final f = gatewayFailure(e, what);
    switch (f.code) {
      case PluxErrorCode.assuranceInsufficient || PluxErrorCode.deviceRevoked:
        auth.lowerAssurance();
      case PluxErrorCode.userTokenInvalid:
        _users.clear();
      default:
        break;
    }
    return f;
  }
}

final class _Exchanged {
  const _Exchanged(this.subject, this.token);

  /// SHA-256 of the host's token the exchange was made for, so a token of
  /// another user never reuses it.
  final String subject;

  final UserToken token;
}
