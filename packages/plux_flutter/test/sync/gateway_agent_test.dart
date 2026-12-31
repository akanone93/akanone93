// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'dart:async';
import 'dart:convert';
import 'dart:typed_data';

import 'package:crypto/crypto.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:plux_flutter/src/data/client.dart';
import 'package:plux_flutter/src/data/failure.dart';
import 'package:plux_flutter/src/data/gateway.dart';
import 'package:plux_flutter/src/data/spec.dart';
import 'package:plux_flutter/src/data/transport.dart';
import 'package:plux_flutter/src/errors/plux_exception.dart';
import 'package:plux_flutter/src/security/attestation.dart';
import 'package:plux_flutter/src/security/device_keys.dart';
import 'package:plux_flutter/src/security/sca.dart';
import 'package:plux_flutter/src/sync/api_client.dart';
import 'package:plux_flutter/src/sync/device_auth.dart';
import 'package:plux_flutter/src/sync/gateway_agent.dart';
import 'package:plux_flutter/src/sync/sync_engine.dart';

import 'fake_device.dart';

const _challengePath = '/plux.v1.DeviceService/CreateRegistrationChallenge';
const _registerPath = '/plux.v1.DeviceService/RegisterAttestedDevice';
const _enrolPath = '/plux.v1.DeviceService/EnrolScaKey';
const _refreshPath = '/plux.v1.TokenService/RefreshDeviceToken';
const _callPath = '/plux.v1.GatewayService/Call';
const _invokePath = '/plux.v1.FunctionService/Invoke';
const _exchangePath = '/plux.v1.TokenService/ExchangeUserToken';
const _waitingPath = '/plux.v1.ScaService/GetAppApproval';
const _answerPath = '/plux.v1.ScaService/AnswerAppApproval';
const _endPath = '/plux.v1.ScaService/EndAppApprovals';
const _scaPath = '/plux.v1.ScaService/CreateTransactionChallenge';

final _registration = Uint8List.fromList([for (var i = 1; i <= 32; i++) i]);
final _scaChallenge = Uint8List.fromList([for (var i = 50; i < 66; i++) i]);

String _b64url(List<int> bytes) => base64Url.encode(bytes).replaceAll('=', '');

final class _Seen {
  _Seen(this.path, this.headers, this.body);
  final String path;
  final Map<String, String> headers;
  final Map<String, Object?> body;

  Map<String, Object?> get proof => jsonDecode(
    utf8.decode(
      base64Url.decode(base64Url.normalize(headers['dpop']!.split('.')[1])),
    ),
  ) as Map<String, Object?>;
}

http.Response _json(Object body, {int status = 200}) =>
    http.Response(jsonEncode(body), status);

http.Response _plx(int status, String code, String plx) =>
    _json({'code': code, 'message': '$plx: refused'}, status: status);

final class _Rig {
  _Rig({bool sca = false}) {
    client = MockClient((req) async {
      final text = utf8.decode(req.bodyBytes);
      seen.add(
        _Seen(
          req.url.path,
          req.headers,
          text.isEmpty ? {} : jsonDecode(text) as Map<String, Object?>,
        ),
      );
      final queued = script[req.url.path];
      if (queued != null && queued.isNotEmpty) return queued.removeAt(0)();
      return _default(req.url.path);
    });
    api = PluxApiClient(client, Uri.parse('https://plux.example/'));
    auth = DeviceAuth(
      api: api,
      keys: keys,
      attestation: attestation,
      credentials: credentials,
      appId: 'app_1',
      environment: 'production',
      device: DeviceInfo(
        platform: 'android',
        osVersion: '14',
        runtimeVersion: '0.1.0',
        hostBuild: '7',
      ),
      enrolSca: sca,
      onAttestation: reports.add,
      clock: () => now,
    );
    agent = GatewayAgent(api: api, auth: auth, clock: () => now);
  }

  late final http.Client client;
  late final PluxApiClient api;
  late final DeviceAuth auth;
  late final GatewayAgent agent;
  final List<_Seen> seen = [];
  final Map<String, List<FutureOr<http.Response> Function()>> script = {};
  final keys = FakeDeviceKeys();
  final attestation = FakeAttestation();
  final credentials = MemoryCredentialStore();
  final reports = <Map<String, Object?>>[];
  var now = DateTime.utc(2026, 10, 10, 12);
  var exchanges = 0;
  var devices = 0;
  var tokens = 0;

  http.Response _default(String path) => switch (path) {
    _challengePath => _json({
      'challenge': base64.encode(_registration),
      'expiresAt': '2100-01-01T00:00:00Z',
    }),
    _registerPath => _json({
      'device': {'id': 'dev-${++devices}'},
    }),
    _enrolPath => _json({'scaJkt': 'stored-jkt'}),
    _refreshPath => _json({
      'accessToken': 'tok-${++tokens}',
      'expiresAt': now.add(const Duration(minutes: 15)).toIso8601String(),
      'tokenType': 'DPoP',
    }),
    _callPath => _json({
      'status': 200,
      'headers': {'Content-Type': 'application/json'},
      'body': base64.encode(utf8.encode('{"ok":true}')),
    }),
    _invokePath => _json({'output': base64.encode(utf8.encode('{"v":1}'))}),
    _exchangePath => _json({
      'accessToken': 'utok-${++exchanges}',
      'issuedTokenType': 'urn:ietf:params:oauth:token-type:access_token',
      'expiresAt': now.add(const Duration(minutes: 5)).toIso8601String(),
    }),
    _scaPath => _json({
      'challengeId': 'ch-1',
      'challenge': base64.encode(_scaChallenge),
      'expiresAt': '2100-01-01T00:00:00Z',
    }),
    _ => _json(<String, Object?>{}),
  };

  List<String> get paths => [for (final s in seen) s.path];
  List<_Seen> at(String path) => [
    for (final s in seen)
      if (s.path == path) s,
  ];
}

GatewayRequest _request({
  String upstream = 'ledger',
  String? userToken,
  Confirmation? confirmation,
  int maxResponse = 1024,
  Duration timeout = const Duration(seconds: 5),
}) => GatewayRequest(
  upstream: upstream,
  operation: 'transfer',
  method: 'POST',
  path: '/transfers?x=1',
  headers: const {'content-type': 'application/json'},
  body: Uint8List.fromList(utf8.encode('{"a":1}')),
  maxRequestBytes: 1024,
  maxResponseBytes: maxResponse,
  timeout: timeout,
  userToken: userToken,
  confirmation: confirmation,
);

void main() {
  group('the route', () {
    test('authenticates a stream with the token and a proof of that request, and sends no call [SEC-030] [SEC-021]', () async {
      final rig = _Rig();
      final route = await rig.agent.route(
        const GatewayRouteRequest(
          upstream: 'ledger',
          method: 'GET',
          path: '/notifications?after=3',
          plugin: 'bank',
        ),
      );
      expect(
        route.url.toString(),
        'https://plux.example/gateway/v1/ledger/notifications?after=3',
      );
      expect(route.headers['Authorization'], 'DPoP tok-1');
      expect(route.headers['Plux-Plugin'], 'bank');
      expect(route.headers, isNot(contains('Plux-User-Token')));
      expect(route.headers, isNot(contains('Plux-Operation')));
      final claims = jsonDecode(
        utf8.decode(
          base64Url.decode(
            base64Url.normalize(route.headers['DPoP']!.split('.')[1]),
          ),
        ),
      ) as Map<String, Object?>;
      expect(claims['htm'], 'GET');
      expect(
        claims['htu'],
        'https://plux.example/gateway/v1/ledger/notifications',
        reason: 'the query is not part of the proof',
      );
      expect(
        claims['ath'],
        _b64url(sha256.convert(ascii.encode('tok-1')).bytes),
      );
      expect(rig.at(_callPath), isEmpty);
    });

    test('exchanges the host token once per upstream and carries the user token and the typed fields [SEC-026] [SEC-032]', () async {
      final rig = _Rig();
      final confirmation = Confirmation(
        challengeId: 'ch-9',
        signature: Uint8List.fromList(List.filled(64, 251)),
        summary: const TransactionSummary(
          amount: '1',
          currency: 'EUR',
          payee: 'x',
        ),
        expiresAt: DateTime.utc(2100),
      );
      final first = await rig.agent.route(
        GatewayRouteRequest(
          upstream: 'ledger',
          method: 'POST',
          path: '/files',
          operation: 'upload',
          userToken: 'host-1',
          confirmation: confirmation,
        ),
      );
      final second = await rig.agent.route(
        const GatewayRouteRequest(
          upstream: 'ledger',
          method: 'GET',
          path: '/notifications',
          userToken: 'host-1',
        ),
      );
      expect(rig.exchanges, 1);
      expect(first.headers['Plux-User-Token'], 'utok-1');
      expect(second.headers['Plux-User-Token'], 'utok-1');
      expect(first.headers['Plux-Operation'], 'upload');
      expect(first.headers['Plux-Challenge-Id'], 'ch-9');
      expect(
        first.headers['Plux-Transaction-Signature'],
        _b64url(List.filled(64, 251)),
        reason: 'unpadded base64url, as the route reads it',
      );
      expect(second.headers['DPoP'], isNot(first.headers['DPoP']));
    });

    test('a refused exchange is a data failure with its code and nothing is routed [SEC-026]', () async {
      final rig = _Rig();
      rig.script[_exchangePath] = [
        () => _plx(401, 'unauthenticated', 'PLX-6016'),
      ];
      await expectLater(
        rig.agent.route(
          const GatewayRouteRequest(
            upstream: 'ledger',
            method: 'GET',
            path: '/n',
            userToken: 'bad',
          ),
        ),
        throwsA(
          isA<DataFailure>().having(
            (f) => f.code,
            'code',
            PluxErrorCode.userTokenInvalid,
          ),
        ),
      );
    });
  });

  group('the call', () {
    test('carries the device token and a DPoP proof bound to the gateway route and the token [SEC-020] [SEC-030]', () async {
      final rig = _Rig();
      final res = await rig.agent.call(_request());
      expect(res.status, 200);
      expect(res.json, {'ok': true});
      expect(res.bytes, 11);

      final call = rig.at(_callPath).single;
      expect(call.headers['authorization'], 'DPoP tok-1');
      expect(call.headers, isNot(contains('plux-user-token')));
      final claims = call.proof;
      expect(claims['htm'], 'POST');
      expect(claims['htu'], 'https://plux.example$_callPath');
      expect(
        claims['ath'],
        _b64url(sha256.convert(ascii.encode('tok-1')).bytes),
      );
      expect(call.body['upstream'], 'ledger');
      expect(call.body['operation'], 'transfer');
      expect(call.body['method'], 'POST');
      expect(call.body['path'], '/transfers?x=1');
      expect(call.body['headers'], {'content-type': 'application/json'});
      expect(
        utf8.decode(base64.decode(call.body['body']! as String)),
        '{"a":1}',
      );
      expect(call.body, isNot(contains('transactionChallengeId')));
      expect(call.body, isNot(contains('transactionSignature')));
    });

    test(
      'a confirmation travels as the challenge ID and the signature [SEC-032]',
      () async {
        final rig = _Rig();
        final signature = Uint8List.fromList(List.filled(64, 7));
        await rig.agent.call(
          _request(
            confirmation: Confirmation(
              challengeId: 'ch-9',
              signature: signature,
              summary: const TransactionSummary(
                amount: '1',
                currency: 'EUR',
                payee: 'Ada',
              ),
              expiresAt: DateTime.utc(2100),
            ),
          ),
        );
        final body = rig.at(_callPath).single.body;
        expect(body['transactionChallengeId'], 'ch-9');
        expect(
          base64.decode(body['transactionSignature']! as String),
          signature,
        );
      },
    );

    test('a response over the limit or not JSON is a typed failure [LIM-004] [DAT-004]', () async {
      final rig = _Rig();
      await expectLater(
        rig.agent.call(_request(maxResponse: 5)),
        throwsA(
          isA<DataFailure>().having(
            (f) => f.code,
            'code',
            PluxErrorCode.dataSizeExceeded,
          ),
        ),
      );
      rig.script[_callPath] = [
        () => _json({
          'status': 200,
          'body': base64.encode(utf8.encode('not json')),
        }),
      ];
      await expectLater(
        rig.agent.call(_request()),
        throwsA(
          isA<DataFailure>().having(
            (f) => f.code,
            'code',
            PluxErrorCode.dataMappingFailed,
          ),
        ),
      );
    });

    test('an upstream error status and its empty body come back as they are [DAT-001]', () async {
      final rig = _Rig();
      rig.script[_callPath] = [
        () => _json({'status': 503}),
      ];
      final res = await rig.agent.call(_request());
      expect((res.status, res.json, res.bytes), (503, null, 0));
    });

    test('a token the server no longer accepts is replaced once, then the call repeats [SEC-021]', () async {
      final rig = _Rig();
      rig.script[_callPath] = [
        () => _json({
          'code': 'unauthenticated',
          'message': 'expired',
        }, status: 401),
      ];
      await rig.agent.call(_request());
      expect(rig.at(_callPath), hasLength(2));
      expect(rig.at(_callPath).last.headers['authorization'], 'DPoP tok-2');
    });

    test('two calls refused with one token replace it once, however late the '
        'second refusal comes [SEC-021]', () async {
      final rig = _Rig();
      http.Response expired() =>
          _json({'code': 'unauthenticated', 'message': 'expired'}, status: 401);
      final late = Completer<void>();
      rig.script[_callPath] = [
        expired,
        () => late.future.then((_) => expired()),
      ];
      final first = rig.agent.call(_request());
      final second = rig.agent.call(_request());
      await first;
      expect(rig.at(_refreshPath), hasLength(2));
      late.complete();
      await second;
      expect(rig.at(_refreshPath), hasLength(2), reason: 'tok-2 is good');
      expect(rig.at(_callPath).map((s) => s.headers['authorization']), [
        'DPoP tok-1',
        'DPoP tok-1',
        'DPoP tok-2',
        'DPoP tok-2',
      ]);
    });

    test('two calls at once that are asked for a nonce each repeat once with '
        'it, on one token [SEC-021] [SEC-024]', () async {
      final rig = _Rig();
      http.Response wanted() => http.Response(
        jsonEncode({'code': 'unauthenticated', 'message': 'nonce'}),
        401,
        headers: {
          'dpop-nonce': 'n-1',
          'www-authenticate': 'DPoP error="use_dpop_nonce"',
        },
      );
      rig.script[_callPath] = [wanted, wanted];
      await Future.wait([
        rig.agent.call(_request()),
        rig.agent.call(_request()),
      ]);
      expect(rig.at(_callPath), hasLength(4));
      expect(rig.at(_callPath).skip(2).map((s) => s.proof['nonce']), [
        'n-1',
        'n-1',
      ]);
      expect(rig.at(_refreshPath), hasLength(1));
    });

    test('the server\'s nonce is used on the repeat [SEC-024]', () async {
      final rig = _Rig();
      rig.script[_callPath] = [
        () => http.Response(
          jsonEncode({'code': 'unauthenticated', 'message': 'nonce'}),
          401,
          headers: {
            'dpop-nonce': 'n-1',
            'www-authenticate': 'DPoP error="use_dpop_nonce"',
          },
        ),
      ];
      await rig.agent.call(_request());
      expect(rig.at(_callPath).last.proof['nonce'], 'n-1');
      expect(rig.at(_callPath), hasLength(2));
      expect(rig.at(_refreshPath), hasLength(1), reason: 'same token');
    });

    test('the call times out with data.requestTimeout [LIM-004]', () async {
      final rig = _Rig();
      final agent = GatewayAgent(
        api: PluxApiClient(
          MockClient((req) async {
            if (req.url.path == _callPath) {
              await Future<void>.delayed(const Duration(seconds: 2));
            }
            return rig.client.send(req).then(http.Response.fromStream);
          }),
          Uri.parse('https://plux.example/'),
        ),
        auth: rig.auth,
      );
      await expectLater(
        agent.call(_request(timeout: const Duration(milliseconds: 50))),
        throwsA(
          isA<DataFailure>().having(
            (f) => f.code,
            'code',
            PluxErrorCode.dataRequestTimeout,
          ),
        ),
      );
    });

    test(
      'the server\'s registered refusals keep their codes [SEC-031] [SEC-030]',
      () async {
        final cases = {
          6060: PluxErrorCode.gatewayUpstreamUnknown,
          6061: PluxErrorCode.gatewayDestinationRefused,
          6062: PluxErrorCode.gatewayUpstreamFailed,
          6063: PluxErrorCode.directDataSourceRefused,
          6064: PluxErrorCode.gatewayRateLimited,
          6070: PluxErrorCode.scaSignatureInvalid,
          6071: PluxErrorCode.scaChallengeInvalid,
          6072: PluxErrorCode.scaDynamicLinkingMismatch,
          6073: PluxErrorCode.transactionRequiresGateway,
          6002: PluxErrorCode.assuranceInsufficient,
          6006: PluxErrorCode.deviceRevoked,
        };
        for (final MapEntry(:key, :value) in cases.entries) {
          final rig = _Rig();
          rig.script[_callPath] = [
            () => _plx(403, 'permission_denied', 'PLX-$key'),
          ];
          await expectLater(
            rig.agent.call(_request()),
            throwsA(isA<DataFailure>().having((f) => f.code, 'code', value)),
          );
        }
      },
    );

    test('a refusal for assurance or a revoked device lowers the level at once [SEC-007]', () async {
      final rig = _Rig();
      await rig.auth.token();
      rig.script[_refreshPath] = [
        () => _json({
          'accessToken': 'tok-x',
          'expiresAt': '2100-01-01T00:00:00Z',
          'assuranceLevel': 'AL2',
        }),
      ];
      rig.auth.forgetToken();
      await rig.auth.token();
      expect(rig.auth.assurance, 2);
      rig.script[_callPath] = [
        () => _plx(403, 'permission_denied', 'PLX-6002'),
      ];
      await expectLater(
        rig.agent.call(_request()),
        throwsA(isA<DataFailure>()),
      );
      expect(rig.auth.assurance, 0);
    });

    test('a network failure or an unanswered call is a network failure, not an http one [DAT-001]', () async {
      final rig = _Rig();
      rig.script[_callPath] = [
        () => _json({'code': 'unavailable', 'message': 'down'}, status: 503),
      ];
      await expectLater(
        rig.agent.call(_request()),
        throwsA(
          isA<DataFailure>().having(
            (f) => f.code,
            'code',
            PluxErrorCode.dataNetworkFailed,
          ),
        ),
      );
    });
  });

  group('the user token', () {
    test('the host token is exchanged for the upstream\'s audience and the Plux token, not the host\'s, goes in Plux-User-Token [SEC-026]', () async {
      final rig = _Rig();
      await rig.agent.call(_request(userToken: 'host-jwt'));
      final x = rig.at(_exchangePath).single;
      expect(x.body, {
        'subjectToken': 'host-jwt',
        'subjectTokenType': 'urn:ietf:params:oauth:token-type:access_token',
        'audience': 'ledger',
      });
      expect(x.headers['authorization'], 'DPoP tok-1');
      expect(x.proof['htu'], 'https://plux.example$_exchangePath');
      final call = rig.at(_callPath).single;
      expect(call.headers['plux-user-token'], 'utok-1');
      expect(jsonEncode(call.body), isNot(contains('host-jwt')));
      expect(jsonEncode(call.body), isNot(contains('utok-1')));
      expect(call.headers.values.join(), isNot(contains('host-jwt')));
      // The exchange comes first.
      expect(
        rig.paths.indexOf(_exchangePath),
        lessThan(rig.paths.indexOf(_callPath)),
      );
    });

    test('is kept per upstream until shortly before it expires, and a different host token exchanges again [SEC-026]', () async {
      final rig = _Rig();
      await rig.agent.call(_request(userToken: 'host-jwt'));
      await rig.agent.call(_request(userToken: 'host-jwt'));
      expect(rig.at(_exchangePath), hasLength(1));
      await rig.agent.call(_request(userToken: 'host-jwt', upstream: 'cards'));
      expect(rig.at(_exchangePath), hasLength(2));
      expect(rig.at(_exchangePath).last.body['audience'], 'cards');
      await rig.agent.call(_request(userToken: 'other-user'));
      expect(rig.at(_exchangePath), hasLength(3));
      expect(rig.at(_callPath).last.headers['plux-user-token'], 'utok-3');

      rig.now = rig.now.add(const Duration(minutes: 5));
      await rig.agent.call(_request(userToken: 'other-user'));
      expect(rig.at(_exchangePath), hasLength(4), reason: 'near expiry');
    });

    Future<void> invoke(
      _Rig rig, {
      String? userToken,
      String name = 'fee.compute',
    }) => rig.agent.invokeFunction(
      function: name,
      version: 7,
      input: Uint8List.fromList(utf8.encode('{}')),
      idempotencyKey: 'key-1',
      userToken: userToken,
    );

    test('a server function receives the host token exchanged for the audience function:<name> in Plux-User-Token [SEC-026] [FN-020]', () async {
      final rig = _Rig();
      await invoke(rig, userToken: 'host-jwt');
      final x = rig.at(_exchangePath).single;
      expect(x.body['audience'], 'function:fee.compute');
      expect(x.body['subjectToken'], 'host-jwt');
      final call = rig.at(_invokePath).single;
      expect(call.headers['plux-user-token'], 'utok-1');
      expect(jsonEncode(call.body), isNot(contains('host-jwt')));
      expect(jsonEncode(call.body), isNot(contains('utok-1')));
      expect(call.headers.values.join(), isNot(contains('host-jwt')));
      expect(
        rig.paths.indexOf(_exchangePath),
        lessThan(rig.paths.indexOf(_invokePath)),
      );
    });

    test('a function with no signed-in user is called with no exchange and no Plux-User-Token [SEC-026] [FN-020]', () async {
      final rig = _Rig();
      await invoke(rig);
      expect(rig.at(_exchangePath), isEmpty);
      expect(
        rig.at(_invokePath).single.headers,
        isNot(contains('plux-user-token')),
      );
    });

    test('the exchange for a function is kept per function and exchanged again for another one or after a refusal [SEC-026]', () async {
      final rig = _Rig();
      await invoke(rig, userToken: 'host-jwt');
      await invoke(rig, userToken: 'host-jwt');
      expect(rig.at(_exchangePath), hasLength(1));
      await invoke(rig, userToken: 'host-jwt', name: 'fee.other');
      expect(rig.at(_exchangePath), hasLength(2));
      expect(rig.at(_exchangePath).last.body['audience'], 'function:fee.other');
      rig.script[_invokePath] = [
        () => _plx(401, 'unauthenticated', 'PLX-6016'),
      ];
      await expectLater(
        invoke(rig, userToken: 'host-jwt'),
        throwsA(
          isA<DataFailure>().having(
            (f) => f.code,
            'code',
            PluxErrorCode.userTokenInvalid,
          ),
        ),
      );
      await invoke(rig, userToken: 'fresh-jwt');
      expect(
        rig.at(_exchangePath),
        hasLength(3),
        reason: 'the refusal cleared them',
      );
      expect(rig.at(_exchangePath).last.body['subjectToken'], 'fresh-jwt');
    });

    test('a host token the exchange refuses fails the call with PLX-6016 and nothing reaches the server function [SEC-026]', () async {
      final rig = _Rig();
      rig.script[_exchangePath] = [
        () => _plx(401, 'unauthenticated', 'PLX-6016'),
      ];
      await expectLater(
        invoke(rig, userToken: 'bad'),
        throwsA(
          isA<DataFailure>().having(
            (f) => f.code,
            'code',
            PluxErrorCode.userTokenInvalid,
          ),
        ),
      );
      expect(rig.at(_invokePath), isEmpty);
    });

    test('a source that is not auth sends none, and an invalid host token is PLX-6016 [SEC-026]', () async {
      final rig = _Rig();
      await rig.agent.call(_request());
      expect(rig.at(_exchangePath), isEmpty);
      rig.script[_exchangePath] = [
        () => _plx(401, 'unauthenticated', 'PLX-6016'),
      ];
      await expectLater(
        rig.agent.call(_request(userToken: 'bad')),
        throwsA(
          isA<DataFailure>().having(
            (f) => f.code,
            'code',
            PluxErrorCode.userTokenInvalid,
          ),
        ),
      );
      expect(
        rig.at(_callPath),
        hasLength(1),
        reason: 'nothing reached the upstream',
      );
    });
  });

  group('enrolment', () {
    test('registration creates the SCA key for the registration challenge and registers it with its own evidence [SEC-027]', () async {
      final rig = _Rig(sca: true)
        ..keys.chain = [
          Uint8List.fromList([1, 2]),
        ]
        ..attestation.evidence = AndroidEvidence(
          keyAttestationChain: [
            Uint8List.fromList([1, 2]),
          ],
          playIntegrityToken: 'integrity',
        );
      await rig.auth.token();
      final sca = rig.keys.stored[scaKeyAlias('app_1', 'production')]!;
      expect(sca.purpose, KeyPurpose.sca);
      expect(rig.keys.challenges, [_registration, _registration]);
      final body = rig.at(_registerPath).single.body;
      expect(
        jsonDecode(
          utf8.decode(base64.decode(body['scaPublicKeyJwk']! as String)),
        ),
        sca.publicKey.jwk,
      );
      final evidence = (body['scaEvidence']! as Map)['android']! as Map;
      expect(evidence['playIntegrityToken'], 'integrity');
      expect(evidence['keyAttestationChain'], isNotEmpty);
      expect(body['dpopPublicKeyJwk'], isNot(body['scaPublicKeyJwk']));
    });

    test(
      'a device that cannot make the key registers without it [SEC-027]',
      () async {
        final rig = _Rig(sca: true);
        final keys = _NoScaKeys(rig.keys);
        final auth = DeviceAuth(
          api: rig.api,
          keys: keys,
          attestation: rig.attestation,
          credentials: rig.credentials,
          appId: 'app_1',
          environment: 'production',
          device: const DeviceInfo(
            platform: 'android',
            osVersion: '14',
            runtimeVersion: '0.1.0',
            hostBuild: '7',
          ),
          enrolSca: true,
        );
        await auth.token();
        final body = rig.at(_registerPath).single.body;
        expect(body, isNot(contains('scaPublicKeyJwk')));
        expect(body, isNot(contains('scaEvidence')));
        expect(await auth.ensureSca(), isFalse);
        expect(
          await auth.ensureSca(),
          isFalse,
          reason: 'tried once per launch',
        );
        expect(
          rig.at(_registerPath),
          hasLength(1),
          reason: 'a registered device is not registered again',
        );
        expect(rig.at(_enrolPath), isEmpty);
      },
    );

    test('without the flag no key is made; ensureSca enrols one with '
        'EnrolScaKey, once, and does not register again [SEC-027]', () async {
      final rig = _Rig();
      rig.keys.chain = [
        Uint8List.fromList([7, 7]),
      ];
      rig.attestation.scaEvidence = AndroidEvidence(
        keyAttestationChain: [
          Uint8List.fromList([7, 7]),
        ],
        playIntegrityToken: '',
      );
      await rig.auth.token();
      expect(rig.keys.stored.keys.where((k) => k.contains('sca')), isEmpty);
      expect(
        rig.at(_registerPath).single.body,
        isNot(contains('scaPublicKeyJwk')),
      );

      expect(await rig.auth.ensureSca(), isTrue);
      expect(rig.at(_registerPath), hasLength(1));
      final sca = rig.keys.stored[scaKeyAlias('app_1', 'production')]!;
      final enrol = rig.at(_enrolPath).single;
      expect(enrol.body['challenge'], base64.encode(_registration));
      expect(
        jsonDecode(
          utf8.decode(base64.decode(enrol.body['scaPublicKeyJwk']! as String)),
        ),
        sca.publicKey.jwk,
      );
      expect(
        ((enrol.body['scaEvidence']! as Map)['android']!
            as Map)['keyAttestationChain'],
        [
          base64.encode([7, 7]),
        ],
      );
      expect(
        enrol.headers['authorization'],
        startsWith('DPoP tok-'),
        reason: 'the call is authenticated like any device call',
      );
      expect(enrol.headers, contains('dpop'));
      // The key was created for the fresh challenge and the evidence is
      // bound to the registered keys and the new one (ADR-0012).
      expect(rig.keys.challenges.last, _registration);
      final asked = rig.attestation.enrolments.single;
      expect(asked.challenge, _registration);
      expect(
        asked.jkt,
        rig
            .keys
            .stored[dpopKeyAlias('app_1', 'production')]!
            .publicKey
            .thumbprint,
      );
      expect(
        asked.kaJkt,
        rig
            .keys
            .stored[agreementKeyAlias('app_1', 'production')]!
            .publicKey
            .thumbprint,
      );
      expect(asked.scaJkt, sca.publicKey.thumbprint);

      expect(await rig.auth.ensureSca(), isTrue);
      expect(rig.at(_enrolPath), hasLength(1), reason: 'it has the key now');
      expect(rig.reports.last, {
        'provider': 'play_integrity',
        'result': 'success',
        'assurance_level': 0,
      });
    });

    test('iOS enrols with an assertion over the binding [SEC-027]', () async {
      final rig = _Rig()
        ..attestation.scaEvidence = IosAssertionEvidence(
          Uint8List.fromList([4, 2]),
        );
      await rig.auth.token();
      expect(await rig.auth.ensureSca(), isTrue);
      expect(rig.at(_enrolPath).single.body['scaEvidence'], {
        'ios': {
          'appAttestAssertion': base64.encode([4, 2]),
        },
      });
    });

    test(
      'a refused enrolment leaves no key that looks enrolled [SEC-027]',
      () async {
        final rig = _Rig();
        rig.script[_enrolPath] = [
          () => _plx(403, 'permission_denied', 'PLX-6001'),
        ];
        await rig.auth.token();
        await expectLater(rig.auth.ensureSca(), throwsA(isA<ApiError>()));
        expect(rig.reports.last, {
          'provider': 'development',
          'result': 'failure',
          'assurance_level': 0,
          'error_code': 'PLX-6001',
        });
        expect(rig.keys.stored.keys.where((k) => k.contains('sca')), isEmpty);
        expect(rig.at(_registerPath), hasLength(1));
      },
    );

    test(
      'a device with no registration at all registers, with the key [SEC-027]',
      () async {
        final rig = _Rig();
        expect(await rig.auth.ensureSca(), isTrue);
        expect(rig.at(_registerPath), hasLength(1));
        expect(rig.at(_registerPath).single.body, contains('scaPublicKeyJwk'));
        expect(rig.at(_enrolPath), isEmpty);
      },
    );
  });

  group('what waits for the user in the app', () {
    http.Response needsUser() =>
        _json({'asked': true, 'userTokenRequired': true});
    http.Response waits() => _json({
      'asked': true,
      'approval': {
        'approvalId': 'ap-1',
        'dataSource': 'bank',
        'operation': 'transfer',
        'challenge': base64.encode(_scaChallenge),
        'transactionSummaryJcs': base64.encode(utf8.encode('{"amount":"1"}')),
        'expiresAt': '2100-01-01T00:00:00Z',
      },
    });

    test('an app that asks for no approvals costs one call and no exchange [USSD-028]', () async {
      final rig = _Rig();
      expect(await rig.agent.waitingApproval('host-1'), isNull);
      expect(rig.at(_waitingPath).single.body, {
        'deviceId': 'dev-1',
        'userToken': '',
      });
      expect(rig.at(_exchangePath), isEmpty);
      rig.script[_waitingPath] = [
        () => _json({'code': 'unimplemented', 'message': ''}, status: 404),
      ];
      expect(await rig.agent.waitingApproval('host-1'), isNull);
    });

    test('the host token is exchanged for approvals once the server asks who the user is, and kept [USSD-028] [SEC-026]', () async {
      final rig = _Rig();
      rig.script[_waitingPath] = [needsUser, waits, waits];
      final a = await rig.agent.waitingApproval('host-1');
      expect(a!.id, 'ap-1');
      expect(a.challenge, _scaChallenge);
      expect(utf8.decode(a.summaryJcs), '{"amount":"1"}');
      expect(rig.at(_exchangePath).single.body['audience'], 'plux:approval');
      expect(rig.at(_exchangePath).single.body['subjectToken'], 'host-1');
      expect(rig.at(_waitingPath).last.body['userToken'], 'utok-1');
      expect(rig.at(_waitingPath).last.headers['dpop'], isNotNull);
      await rig.agent.waitingApproval('host-1');
      expect(rig.at(_waitingPath).last.body['userToken'], 'utok-1');

      final signature = Uint8List.fromList(List.filled(64, 9));
      await rig.agent.answerApproval('host-1', a.id, signature);
      await rig.agent.answerApproval('host-1', a.id, null);
      expect(
        [for (final s in rig.at(_answerPath)) s.body],
        [
          {
            'deviceId': 'dev-1',
            'userToken': 'utok-1',
            'approvalId': 'ap-1',
            'approve': true,
            'signature': base64.encode(signature),
          },
          {
            'deviceId': 'dev-1',
            'userToken': 'utok-1',
            'approvalId': 'ap-1',
            'approve': false,
          },
        ],
      );
      expect(rig.at(_exchangePath), hasLength(1));
    });

    test(
      'another user and a sign-out leave the held token behind [USSD-028]',
      () async {
        final rig = _Rig();
        rig.script[_waitingPath] = [needsUser, waits, needsUser, needsUser];
        await rig.agent.waitingApproval('host-1');
        expect(
          await rig.agent.waitingApproval('host-2'),
          isNull,
          reason: 'a server that still does not know the user shows nothing',
        );
        expect(rig.at(_waitingPath)[2].body['userToken'], '');
        expect(rig.at(_exchangePath).last.body['subjectToken'], 'host-2');
        await rig.agent.endApprovals();
        expect(rig.at(_endPath).single.body, {'deviceId': 'dev-1'});
        await rig.agent.waitingApproval('host-2');
        expect(rig.at(_waitingPath).last.body['userToken'], '');
      },
    );

    test('a refusal is a data failure with its code, and a broken approval is one too [USSD-028]', () async {
      final rig = _Rig();
      rig.script[_waitingPath] = [
        () => _plx(403, 'permission_denied', 'PLX-6002'),
        () => _json({
          'asked': true,
          'approval': {'approvalId': 'ap-1', 'challenge': '?'},
        }),
      ];
      await expectLater(
        rig.agent.waitingApproval('host-1'),
        throwsA(
          isA<DataFailure>().having(
            (f) => f.code,
            'code',
            PluxErrorCode.assuranceInsufficient,
          ),
        ),
      );
      await expectLater(
        rig.agent.waitingApproval('host-1'),
        throwsA(isA<DataFailure>()),
      );
    });
  });

  group('a transaction, from the challenge to the call', () {
    test('the challenge carries the values the server resolved for display [DAT-093]', () async {
      final rig = _Rig(sca: true);
      rig.script[_scaPath] = [
        () => _json({
          'challengeId': 'ch-2',
          'challenge': base64.encode(_scaChallenge),
          'expiresAt': '2100-01-01T00:00:00Z',
          'displayed': [
            {'label': 'Pool account', 'value': 'ACC-7'},
            {'label': 7, 'value': 'dropped: no label'},
          ],
        }),
        () => _json({
          'challengeId': 'ch-3',
          'challenge': base64.encode(_scaChallenge),
          'expiresAt': '2100-01-01T00:00:00Z',
        }),
      ];
      final c = await rig.agent.challenge(
        dataSource: 'bank',
        operation: 'transfer',
        summaryJcs: Uint8List.fromList([123, 125]),
      );
      expect(c.displayed.map((d) => (d.label, d.value)), [
        ('Pool account', 'ACC-7'),
      ]);
      final none = await rig.agent.challenge(
        dataSource: 'bank',
        operation: 'transfer',
        summaryJcs: Uint8List.fromList([123, 125]),
      );
      expect(none.displayed, isEmpty);
    });

    testWidgets(
      'runs challenge, sheet, system prompt, signature and then the gateway call, in that order [SEC-027] [SEC-028] [SEC-032]',
      (tester) async {
        final rig = _Rig(sca: true);
        final order = <String>[];
        final signer = _Signer(order);
        late BuildContext screen;
        final sca = ScaService(
          challenges: _Challenges(rig, order),
          keys: rig.keys,
          signer: signer,
          confirmer: _Confirmer(order),
          alias: scaKeyAlias('app_1', 'production'),
          context: () => screen,
        );
        await tester.pumpWidget(
          MaterialApp(
            home: Builder(
              builder: (c) {
                screen = c;
                return const SizedBox();
              },
            ),
          ),
        );
        await rig.auth.token();
        final client = DataClient(
          transport: _Unused(),
          auth: AuthSession(() => null),
          limits: () => DataLimits.of(const {}),
          environment: 'production',
          record: (name, {fields = const {}, route = '', pluginKey = ''}) {},
          report: (_) {},
          gateway: _AgentGateway(rig, order),
          authoriser: sca,
        );
        const mapping = TransactionMapping(
          amount: '/amount',
          currency: '/currency',
          payee: '/to',
        );
        final spec = DataSourceSpec(
          id: 'id',
          name: 'bank',
          kind: DataKind.rest,
          type: 'int',
          transaction: mapping,
          operations: const {
            'transfer': OperationSpec(
              name: 'transfer',
              path: '/t',
              auth: false,
            ),
          },
        );
        order.clear();
        rig.seen.clear();
        await client.call(
          spec,
          spec.operations['transfer']!,
          const DataCaller(pluginKey: 'bank', domains: []),
          {'amount': '12.50', 'currency': 'EUR', 'to': 'Ada'},
        );
        expect(order, ['challenge', 'sheet', 'prompt', 'call']);
        expect(rig.paths, [_scaPath, _callPath]);

        final summary = utf8.encode(
          '{"amount":"12.50","currency":"EUR","payee":"Ada"}',
        );
        final challenge = rig.at(_scaPath).single.body;
        expect(challenge['deviceId'], 'dev-1');
        expect(challenge['dataSource'], 'bank');
        expect(challenge['operation'], 'transfer');
        expect(
          base64.decode(challenge['transactionSummaryJcs']! as String),
          summary,
        );
        expect(signer.signed, [..._scaChallenge, ...summary]);

        final call = rig.at(_callPath).single.body;
        expect(call['transactionChallengeId'], 'ch-1');
        expect(
          base64.decode(call['transactionSignature']! as String),
          Uint8List.fromList(List.filled(64, 4)),
        );
        expect(call['body'], isNotNull);
        expect(
          utf8.decode(base64.decode(call['body']! as String)),
          '{"amount":"12.50","currency":"EUR","to":"Ada"}',
        );
      },
    );
  });
}

/// Delegates to [inner] but cannot create SCA keys, as a device without a
/// screen lock.
final class _NoScaKeys implements DeviceKeys {
  _NoScaKeys(this.inner);
  final FakeDeviceKeys inner;

  @override
  Future<DeviceKey> create(
    String alias,
    KeyPurpose purpose, {
    Uint8List? challenge,
    bool strongBox = true,
  }) {
    if (purpose == KeyPurpose.sca) {
      throw const PluxException(PluxErrorCode.deviceKeyUnavailable, 'no lock');
    }
    return inner.create(alias, purpose, challenge: challenge);
  }

  @override
  Future<DeviceKey?> load(String alias, KeyPurpose purpose) =>
      inner.load(alias, purpose);

  @override
  Future<Uint8List> sign(String alias, Uint8List data) =>
      inner.sign(alias, data);

  @override
  Future<Uint8List> agree(String alias, EcPublicKey peer) =>
      inner.agree(alias, peer);

  @override
  Future<void> delete(String alias) => inner.delete(alias);
}

final class _Challenges implements ChallengeSource {
  _Challenges(this.rig, this.order);
  final _Rig rig;
  final List<String> order;

  @override
  Future<TransactionChallenge> challenge({
    required String dataSource,
    required String operation,
    required Uint8List summaryJcs,
  }) {
    order.add('challenge');
    return rig.agent.challenge(
      dataSource: dataSource,
      operation: operation,
      summaryJcs: summaryJcs,
    );
  }

  @override
  Future<bool> ensureEnrolled() => rig.agent.ensureEnrolled();
}

final class _Confirmer implements TransactionConfirmer {
  _Confirmer(this.order);
  final List<String> order;

  @override
  Future<bool> confirm(
    BuildContext context,
    TransactionSummary summary, {
    List<DisplayedValue> displayed = const [],
  }) async {
    order.add('sheet');
    return true;
  }
}

final class _Signer implements UserAuthSigner {
  _Signer(this.order);
  final List<String> order;
  Uint8List? signed;

  @override
  Future<Uint8List> signWithUser(
    String alias,
    Uint8List data, {
    required String title,
    required String subtitle,
  }) async {
    order.add('prompt');
    signed = data;
    return Uint8List.fromList(List.filled(64, 4));
  }
}

final class _AgentGateway implements GatewayTransport {
  _AgentGateway(this.rig, this.order);
  final _Rig rig;
  final List<String> order;

  @override
  Future<DataResponse> call(GatewayRequest request) {
    order.add('call');
    return rig.agent.call(request);
  }

  @override
  Future<GatewayRoute> route(GatewayRouteRequest request) =>
      rig.agent.route(request);
}

final class _Unused implements DataTransport {
  @override
  Future<DataResponse> send(DataRequest request) =>
      throw StateError('a transaction never goes direct');

  @override
  Future<void> close() async {}
}
