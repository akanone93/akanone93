// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

// The way of a direct or sealed call from the request to the answer.
// Verifies: SEC-033, SEC-034, SEC-035.
library;

import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:crypto/crypto.dart' show sha256;
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:plux_flutter/plux_flutter.dart'
    show PluxApplicationSecurity, PluxErrorCode, PluxException;
import 'package:plux_flutter/src/actions/action_error.dart';
import 'package:plux_flutter/src/data/failure.dart';
import 'package:plux_flutter/src/data/gateway.dart';
import 'package:plux_flutter/src/data/stream_transport.dart';
import 'package:plux_flutter/src/sealed/application_calls.dart';
import 'package:plux_flutter/src/sealed/hpke.dart';
import 'package:plux_flutter/src/sealed/phone_hints.dart';
import 'package:plux_flutter/src/sealed/sealed_call.dart';
import 'package:plux_flutter/src/security/aead.dart';
import 'package:plux_flutter/src/security/software_keys.dart';
import 'package:plux_flutter/src/store/kv_store.dart' show SecretStore;
import 'package:plux_flutter/src/sync/api_client.dart' show GatewayReply;

typedef _Json = Map<String, Object?>;

final _vectors = jsonDecode(
  File('../../schema/testdata/sealed/vectors.json').readAsStringSync(),
) as _Json;
final _document = _vectors['keyDocument']! as _Json;
final _now = DateTime.fromMillisecondsSinceEpoch(_document['now']! as int);

String _compact(Object? v) {
  final m = v! as _Json;
  String part(List<int> b) => base64Url.encode(b).replaceAll('=', '');
  return [
    part(utf8.encode(m['header']! as String)),
    part(utf8.encode(m['payload']! as String)),
    part(base64Decode(m['signature']! as String)),
  ].join('.');
}

String _refused(String reason) => _compact(
  (_document['refused']! as List<Object?>).cast<_Json>().firstWhere(
    (v) => v['reason'] == reason,
  )['document'],
);

final class _Fixed implements Encapsulation {
  @override
  Future<Encapsulated> agree(Uint8List receiver) async => softwareEphemeral(
    receiver,
    scalar: BigInt.parse(_vectors['ephemeralPrivate']! as String, radix: 16),
  );
}

/// Records what is sealed: with it the test reads a call as the application
/// would after opening it.
final class _Reading implements Aead {
  final sealed = <Uint8List>[];

  @override
  Uint8List seal(Uint8List k, Uint8List n, Uint8List plain, Uint8List aad) {
    sealed.add(Uint8List.fromList(plain));
    return const DartAead().seal(k, n, plain, aad);
  }

  @override
  Uint8List? open(Uint8List k, Uint8List n, Uint8List c, Uint8List aad) =>
      const DartAead().open(k, n, c, aad);
}

final class _Secrets implements SecretStore {
  final values = <String, String>{};
  @override
  Future<String?> read(String name) async => values[name];
  @override
  Future<void> write(String name, String value) async => values[name] = value;
  @override
  Future<void> delete(String name) async => values.remove(name);
}

List<int> _field(List<int> b) => [
  ...(ByteData(4)..setUint32(0, b.length)).buffer.asUint8List(),
  ...b,
];

List<Uint8List> _fields(Uint8List inner, {int count = 6}) {
  final out = <Uint8List>[];
  var at = 0;
  for (var i = 0; i < count; i++) {
    final n = ByteData.sublistView(inner, at).getUint32(0);
    out.add(Uint8List.sublistView(inner, at + 4, at + 4 + n));
    at += 4 + n;
  }
  return out;
}

/// The key of the accepted document that seals the calls.
Uint8List _channelKey() {
  final payload = jsonDecode(
    (_document['accepted']! as _Json)['payload']! as String,
  ) as _Json;
  final keys = (payload['keys']! as List<Object?>).cast<String>();
  final id = _document['keyId']! as String;
  for (final k in keys) {
    final w = k.split(' ');
    final public = base64Url.decode(base64Url.normalize(w[2]));
    if (base64Url.encode(applicationKeyId(public)).replaceAll('=', '') == id) {
      return public;
    }
  }
  throw StateError('no key $id');
}

/// The application's answer to the call sealed with the fixed key.
Future<Uint8List> _answer(int status, Object? content, {int? message}) async {
  final c = await HpkeContext.create(
    _channelKey(),
    utf8.encode('example sealed call'),
    encapsulation: _Fixed(),
  );
  final bound = Uint8List.fromList([
    ..._field(utf8.encode('app_example')),
    ..._field(utf8.encode(message == null ? 'answer' : 'message')),
    1,
    if (message != null)
      ...(ByteData(8)..setUint64(0, message)).buffer.asUint8List(),
  ]);
  final secret = c.exporter.export(bound, 44);
  final plain = [status, ..._field(utf8.encode(jsonEncode(content)))];
  final padded = Uint8List(paddedLength(plain.length))..setAll(0, plain);
  return Uint8List.fromList([
    1,
    ...const DartAead().seal(
      secret.sublist(0, 32),
      secret.sublist(32),
      padded,
      bound,
    ),
  ]);
}

GatewayRequest _request({bool sealed = true, int maxResponse = 4096}) =>
    GatewayRequest(
      upstream: 'accounts',
      operation: 'list',
      method: 'POST',
      path: '/',
      headers: const {},
      body: utf8.encode('{"a":1}'),
      maxRequestBytes: 1024,
      maxResponseBytes: maxResponse,
      timeout: const Duration(milliseconds: 400),
      plugin: 'home',
      userToken: 'user-token',
      application: ApplicationCall(
        name: 'example.List',
        sealed: sealed,
        language: 'am',
        plugin: 'home',
        digest: 'ab' * 32,
      ),
    );

PluxApplicationSecurity _security({
  Uri? second,
  Map<String, String>? roots,
  String label = 'example',
  Set<PluxPhoneHint> hints = const {},
}) => PluxApplicationSecurity(
  application: 'app_example',
  label: label,
  environment: 'test',
  roots: roots ?? (_document['roots']! as _Json).cast(),
  keysPath: '/keys',
  secondAddress: second,
  hints: hints,
);

final class _Rig {
  _Rig({
    Uri? second,
    http.Client Function()? client,
    _Secrets? secrets,
    Set<PluxPhoneHint> hints = const {},
  }) : secrets = secrets ?? _Secrets() {
    calls = ApplicationCalls(
      security: _security(second: second, hints: hints),
      hints: (asked) async => {for (final h in asked) h.name: 'no'},
      appVersion: '1.2.3',
      secrets: this.secrets,
      aead: aead,
      encapsulation: _Fixed(),
      client: client ?? () => throw StateError('no second address'),
      clock: () => _now,
    );
  }

  final _Secrets secrets;
  final aead = _Reading();
  late final ApplicationCalls calls;
  final seen = <GatewayRequest>[];
  String document = _compact(_document['accepted']);
  Future<GatewayReply> Function(int call) answer = (_) async => GatewayReply(
    status: 200,
    headers: const {},
    body: await _answer(0, {'ok': true}),
  );
  var _count = 0;

  Iterable<GatewayRequest> get documents =>
      seen.where((r) => r.path == '/keys');
  Iterable<GatewayRequest> get sent => seen.where((r) => r.path == '/');

  Future<GatewayReply> send(GatewayRequest r) async {
    seen.add(r);
    return r.path == '/keys'
        ? GatewayReply(
            status: 200,
            headers: const {},
            body: ascii.encode(document),
          )
        : answer(++_count);
  }

  Future<Object?> call([GatewayRequest? r]) async =>
      (await calls.call(r ?? _request(), send)).json;
}

GatewayReply _status(int status, [Object? body]) => GatewayReply(
  status: status,
  headers: const {},
  body: body == null ? Uint8List(0) : utf8.encode(jsonEncode(body)),
);

Matcher _fails(PluxErrorCode code) =>
    throwsA(isA<DataFailure>().having((f) => f.code, 'code', code));

void main() {
  test('a sealed call shows the gateway only its source and size', () async {
    final rig = _Rig();
    expect(await rig.call(), {'ok': true});
    final r = rig.sent.single;
    expect((r.method, r.path, r.operation, r.plugin), ('POST', '/', '', ''));
    expect(r.userToken, isNull);
    expect(r.application, isNull);
    expect(r.headers.values.toSet(), {callContentType});
    expect(r.body!.length, 1 + 8 + 65 + 256 + 16);
    expect(latin1.decode(r.body!), isNot(contains('example.List')));
  });

  test('the application reads pass, page and content', () async {
    final rig = _Rig();
    await rig.call();
    final f = _fields(rig.aead.sealed.single);
    expect(f.skip(1).map(utf8.decode), [
      'am', 'home', 'ab' * 32, '1.2.3', '{"a":1}', //
    ]);
    final pass = jsonDecode(utf8.decode(f.first)) as _Json;
    expect(pass.keys, ['bh', 'iat', 'nonce', 'op']);
    expect(pass['op'], 'example.List');
    expect(
      base64Url.decode(base64Url.normalize(pass['bh']! as String)),
      sha256.convert(utf8.encode('{"a":1}')).bytes,
    );
    expect(pass['iat'], matches(r'^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{3}Z$'));
    expect(
      base64Url.decode(base64Url.normalize(pass['nonce']! as String)),
      hasLength(16),
    );
    await rig.call();
    final next =
        jsonDecode(utf8.decode(_fields(rig.aead.sealed.last).first)) as _Json;
    expect(next['nonce'], isNot(pass['nonce']));
  });

  test('a pass carries the hints the host asks for, and no others '
      '[SEC-113]', () async {
    final rig = _Rig(hints: {PluxPhoneHint.call, PluxPhoneHint.remote});
    await rig.call();
    final pass =
        jsonDecode(utf8.decode(_fields(rig.aead.sealed.single).first)) as _Json;
    expect(pass['hints'], {'call': 'no', 'remote': 'no'});
  });

  test('a direct call has the same fields, readable', () async {
    final rig = _Rig()..answer = (_) async => _status(200, {'n': 2});
    expect(await rig.call(_request(sealed: false)), {'n': 2});
    expect(rig.documents, isEmpty);
    expect(utf8.decode(_fields(rig.sent.single.body!).last), '{"a":1}');
  });

  test('a refusal reaches the page with its code, on both ways', () async {
    final refusal = {
      'code': 'LIMIT',
      'messageKey': 'limit.day',
      'params': {'left': '5'},
    };
    for (final sealed in [true, false]) {
      final rig = _Rig()
        ..answer = (_) async => sealed
            ? GatewayReply(
                status: 200,
                headers: const {},
                body: await _answer(1, refusal),
              )
            : _status(refusedStatus, refusal);
      await expectLater(
        rig.call(_request(sealed: sealed)),
        throwsA(
          isA<DataFailure>()
              .having((f) => f.toActionError().errorCode, 'code', 'LIMIT')
              .having((f) => f.messageKey, 'key', 'limit.day')
              .having((f) => f.params, 'params', {'left': '5'}),
        ),
      );
    }
  });

  test('an answer that is not the answer to this call is refused', () async {
    final good = await _answer(0, {'ok': true});
    for (final body in [
      Uint8List(0),
      utf8.encode('{"ok":true}'),
      Uint8List.fromList(good)..[40] ^= 1,
    ]) {
      final rig = _Rig()
        ..answer = (_) async =>
            GatewayReply(status: 200, headers: const {}, body: body);
      await expectLater(
        rig.call(),
        _fails(PluxErrorCode.applicationAnswerRefused),
      );
    }
  });

  test('an answer over the size limit is refused', () async {
    final rig = _Rig();
    await expectLater(
      rig.call(_request(maxResponse: 4)),
      _fails(PluxErrorCode.dataSizeExceeded),
    );
  });

  group('keys', () {
    test('one document serves many calls and the next start', () async {
      final rig = _Rig();
      await Future.wait([rig.call(), rig.call()]);
      await rig.call();
      expect(rig.documents, hasLength(1));
      final next = _Rig(secrets: rig.secrets);
      await next.call();
      expect(next.documents, isEmpty);
    });

    test('an unknown key is replaced once, with a new pass', () async {
      final rig = _Rig();
      final good = rig.answer;
      rig.answer = (n) async => n == 1 ? _status(421) : good(n);
      expect(await rig.call(), {'ok': true});
      expect((rig.documents.length, rig.sent.length), (2, 2));
      rig.answer = (_) async => _status(421);
      expect((await rig.calls.call(_request(), rig.send)).status, 421);
      expect(rig.sent, hasLength(4));
    });

    for (final reason in ['signature', 'application', 'weaker', 'ended']) {
      test('nothing is sent with a document refused for: $reason', () async {
        final rig = _Rig()..document = _refused(reason);
        await expectLater(rig.call(), _fails(PluxErrorCode.keyDocumentRefused));
        expect(rig.sent, isEmpty);
      });
    }

    test('the highest number is kept over a start', () async {
      final secrets = _Secrets();
      final first = _Rig(secrets: secrets);
      await first.call();
      final name = first.calls.secretName;
      final number = int.parse(secrets.values[name]!.split(' ').first);
      secrets.values[name] = '${number + 1} gone';
      await expectLater(
        _Rig(secrets: secrets).call(),
        _fails(PluxErrorCode.keyDocumentRefused),
      );
    });
  });

  group('second address', () {
    final second = Uri.parse('https://app.example/direct');
    late List<http.Request> there;
    setUp(() => there = []);
    http.Client client() => MockClient((r) async {
      there.add(r);
      return http.Response.bytes(await _answer(0, {'way': 2}), 200);
    });

    test('gets the same bytes when the gateway does not answer', () async {
      for (final fail in <Future<GatewayReply> Function(int)>[
        (_) => Completer<GatewayReply>().future,
        (_) async => throw const DataFailure(
          ActionErrorKind.network,
          PluxErrorCode.dataNetworkFailed,
          'down',
        ),
      ]) {
        there.clear();
        final rig = _Rig(second: second, client: client)..answer = fail;
        expect(await rig.call(), {'way': 2});
        expect(there.single.url, Uri.parse('https://app.example/direct/'));
        expect(there.single.bodyBytes, rig.sent.single.body);
        expect(there.single.headers, isNot(contains('authorization')));
      }
    });

    test('does not evade a decision of the gateway', () async {
      final rig = _Rig(second: second, client: client)
        ..answer = (_) async => throw const DataFailure(
          ActionErrorKind.custom,
          PluxErrorCode.deviceRevoked,
          'revoked',
        );
      await expectLater(rig.call(), _fails(PluxErrorCode.deviceRevoked));
      expect(there, isEmpty);
    });

    test('never gets a direct call', () async {
      final rig = _Rig(second: second, client: client)
        ..answer = (_) async => throw const DataFailure(
          ActionErrorKind.network,
          PluxErrorCode.dataNetworkFailed,
          'down',
        );
      await expectLater(
        rig.call(_request(sealed: false)),
        _fails(PluxErrorCode.dataNetworkFailed),
      );
      expect(there, isEmpty);
    });
  });

  group('a sealed stream', () {
    Future<(List<Object?>, http.BaseRequest)> receive(
      List<Uint8List> messages,
    ) async {
      final rig = _Rig();
      final (:body, :opener) = await rig.calls.stream(
        _request(),
        _request().application!,
        utf8.encode('{}'),
        rig.send,
        afresh: false,
      );
      late http.BaseRequest seen;
      final client = MockClient.streaming((r, b) async {
        seen = r;
        expect(await b.toBytes(), body);
        return http.StreamedResponse(
          Stream.fromIterable([
            for (final m in messages)
              utf8.encode('data: ${base64Encode(m)}\n\n'),
          ]),
          200,
          headers: {'content-type': 'text/event-stream'},
        );
      });
      final connection = await SocketStreamTransport(client).open(
        StreamRequest(
          kind: StreamKind.sse,
          url: Uri.parse('https://plux.example/x'),
          body: body,
          opener: opener,
          maxMessageBytes: 1024,
          connectTimeout: const Duration(seconds: 1),
        ),
      );
      final got = <Object?>[];
      final done = Completer<void>();
      connection.frames.listen(
        (f) => f.kind == StreamFrameKind.message ? got.add(f.data) : null,
        onError: (Object e) => got.add((e as DataFailure).code),
        onDone: done.complete,
      );
      await done.future;
      return (got, seen);
    }

    test('opens its messages in order', () async {
      final (got, request) = await receive([
        await _answer(0, {'n': 1}, message: 1),
        await _answer(0, {'n': 2}, message: 2),
      ]);
      expect(got, [
        {'n': 1},
        {'n': 2},
      ]);
      expect(request.method, 'POST');
    });

    test('ends at a missing, repeated or refused message', () async {
      final one = await _answer(0, {'n': 1}, message: 1);
      final three = await _answer(0, {'n': 3}, message: 3);
      for (final second in [one, three]) {
        final (got, _) = await receive([one, second, three]);
        expect(got, [
          {'n': 1},
          PluxErrorCode.applicationAnswerRefused,
        ]);
      }
      final (got, _) = await receive([
        await _answer(1, {'code': 'END'}, message: 1),
        three,
      ]);
      expect(got, [PluxErrorCode.dataStreamFailed]);
    });
  });

  test('a wrong configuration fails at the start', () {
    final roots = (_document['roots']! as _Json).cast<String, String>();
    for (final s in [
      _security(label: 'Not A Label'),
      _security(second: Uri.parse('http://app.example')),
      _security(roots: {roots.keys.first: roots.values.first}),
      _security(roots: {'a': 'AAAA', 'b': 'BBBB'}),
    ]) {
      expect(s.check, throwsA(isA<PluxException>()));
    }
    expect(_security().check(), hasLength(2));
  });
}
