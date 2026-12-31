// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

// The session with the application and the signed pass (ADR-0152).
// Verifies: SEC-110, SEC-111.
library;

import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/plux_flutter.dart'
    show PluxApplicationSecurity, PluxApplicationSession, PluxException;
import 'package:plux_flutter/src/data/failure.dart';
import 'package:plux_flutter/src/data/gateway.dart';
import 'package:plux_flutter/src/data/transport.dart';
import 'package:plux_flutter/src/sealed/application_calls.dart';
import 'package:plux_flutter/src/sealed/key_document.dart' show hasLowS;
import 'package:plux_flutter/src/sealed/request_key.dart';
import 'package:plux_flutter/src/security/device_keys.dart';
import 'package:plux_flutter/src/security/p256.dart';
import 'package:plux_flutter/src/security/software_keys.dart';
import 'package:plux_flutter/src/store/kv_store.dart' show SecretStore;
import 'package:plux_flutter/src/sync/api_client.dart' show GatewayReply;
import 'package:plux_flutter/src/verify/jcs.dart';

typedef _Json = Map<String, Object?>;

_Json _read(String name) => jsonDecode(
  File('../../schema/testdata/sealed/$name.json').readAsStringSync(),
) as _Json;

final _vectors = _read('session');
final _roots = ((_read('vectors')['keyDocument']! as _Json)['roots']! as _Json)
    .cast<String, String>();

Uint8List _bytes(String s) => base64Url.decode(base64Url.normalize(s));

final class _Secrets implements SecretStore {
  final values = <String, String>{};
  @override
  Future<String?> read(String name) async => values[name];
  @override
  Future<void> write(String name, String value) async => values[name] = value;
  @override
  Future<void> delete(String name) async => values.remove(name);
}

/// The application's check of a pass.
bool _valid(String label, String pass) {
  final m = (jsonDecode(pass) as _Json).cast<String, String>();
  if (canonicalJson(m) != pass) return false;
  final signature = _bytes(m.remove('sig')!);
  final key = _bytes(m.remove('key')!);
  return hasLowS(signature) &&
      p256Verify(
        key,
        utf8.encode('$label pass 1\u0000${canonicalJson(m)}'),
        signature,
      );
}

final class _Rig {
  _Rig({_Secrets? secrets, RequestKey? key, this.attributes = const {}})
    : secrets = secrets ?? _Secrets() {
    calls = ApplicationCalls(
      security: PluxApplicationSecurity(
        application: 'app_example',
        label: 'example',
        environment: 'test',
        roots: _roots,
        keysPath: '/keys',
        session: PluxApplicationSession(
          start: const {'example.SignIn', 'example.ChooseRole'},
          renew: 'example.Renew',
          end: 'example.SignOut',
          person: '/person',
          role: '/role',
          attributes: attributes,
          endedCodes: const {'session_ended'},
        ),
      ),
      appVersion: '1.2.3',
      requestKey: key,
      sessionSecrets: this.secrets,
      clock: () => now,
    );
  }

  final _Secrets secrets;
  final Map<String, String> attributes;
  var now = DateTime.utc(2026, 12, 31, 6);
  late final ApplicationCalls calls;

  /// The passes that arrived, and what the application answers to each
  /// operation.
  final passes = <_Json>[];
  final raw = <String>[];
  final answers = <String, FutureOr<(int, _Json)> Function(_Json pass)>{};
  var _tokens = 0;

  _Json grant({String person = 'p1', String role = 'customer'}) => {
    'token': 'token-${++_tokens}',
    'expiresAt': now.add(const Duration(minutes: 5)).toIso8601String(),
    'person': person,
    'role': role,
    'name': 'Abebe',
  };

  Future<DataResponse> call(String name, {bool auth = true}) => calls.call(
    GatewayRequest(
      upstream: 'accounts',
      operation: '',
      method: 'POST',
      path: '/',
      headers: const {},
      body: utf8.encode('{}'),
      maxRequestBytes: 1024,
      maxResponseBytes: 4096,
      timeout: const Duration(seconds: 1),
      application: ApplicationCall(
        name: name,
        sealed: false,
        language: 'am',
        plugin: 'home',
        digest: 'ab',
        withSession: auth,
      ),
    ),
    (r) async {
      final n = ByteData.sublistView(r.body!).getUint32(0);
      final text = utf8.decode(r.body!.sublist(4, 4 + n));
      final pass = jsonDecode(text) as _Json;
      raw.add(text);
      passes.add(pass);
      final (status, body) =
          await answers[pass['op']]?.call(pass) ?? (200, <String, Object?>{});
      return GatewayReply(
        status: status,
        headers: const {},
        body: utf8.encode(jsonEncode(body)),
      );
    },
  );

  Future<DataResponse> signIn({
    String person = 'p1',
    String role = 'customer',
  }) {
    answers['example.SignIn'] = (_) => (200, grant(person: person, role: role));
    return call('example.SignIn', auth: false);
  }
}

Matcher _fails(int status) =>
    throwsA(isA<DataFailure>().having((f) => f.status, 'status', status));

void main() {
  group('the pass', () {
    test('of the vectors is read as the application reads it', () {
      final label = _vectors['label']! as String;
      for (final p in (_vectors['passes']! as List).cast<_Json>()) {
        expect(_valid(label, p['pass']! as String), isTrue, reason: '$p');
      }
      for (final p in (_vectors['refusedPasses']! as List).cast<_Json>()) {
        expect(
          _valid(label, p['pass']! as String),
          isFalse,
          reason: '${p['name']}',
        );
      }
      final key = base64Decode(_vectors['requestPublic']! as String);
      expect(
        EcPublicKey(key.sublist(1, 33), key.sublist(33)).thumbprint,
        _vectors['thumbprint'],
      );
    });

    test('is signed with the request key over exactly its members', () async {
      final keys = SoftwareDeviceKeys();
      final key = RequestKey(
        keys,
        'k',
        () => keys.create('k', KeyPurpose.dpop),
      );
      final rig = _Rig(key: key);
      // An ES256 signature is random: both forms of s come up.
      for (var i = 0; i < 8; i++) {
        await rig.call('example.List', auth: false);
      }
      expect(rig.raw.every((p) => _valid('example', p)), isTrue);
      expect({for (final p in rig.passes) p['key']}, hasLength(1));
      expect(rig.passes.first.containsKey('token'), isFalse);
      expect(_valid('other', rig.raw.first), isFalse);
    });

    test('has no signature without a request key', () async {
      final rig = _Rig();
      await rig.call('example.List', auth: false);
      expect(rig.passes.single.keys, ['bh', 'iat', 'nonce', 'op']);
    });
  });

  group('the session', () {
    test('starts, and the page gets everything but the token', () async {
      final rig = _Rig(attributes: const {'name': '/name'});
      final r = await rig.signIn();
      expect(jsonEncode(r.json), isNot(contains('token')));
      expect((r.json! as _Json)['person'], 'p1');
      expect(r.user!.signedIn, isTrue);
      expect(r.user!.changed, isTrue);
      expect(r.user!.role, 'customer');
      expect(r.user!.attributes, {'name': 'Abebe'});
      await rig.call('example.List');
      expect(rig.passes.last['token'], 'token-1');
      // An operation without `auth` does not carry it.
      await rig.call('example.List', auth: false);
      expect(rig.passes.last.containsKey('token'), isFalse);
    });

    test('is needed by a call with auth, which is then not sent', () async {
      final rig = _Rig();
      await expectLater(rig.call('example.List'), _fails(401));
      expect(rig.passes, isEmpty);
    });

    test('may ask for a further step before there is a token', () async {
      final rig = _Rig();
      rig.answers['example.SignIn'] = (_) => (200, {'next': 'code'});
      final r = await rig.call('example.SignIn', auth: false);
      expect(r.json, {'next': 'code'});
      expect(r.user, isNull);
      expect((await rig.calls.user()).signedIn, isFalse);
    });

    test('refuses an answer whose token has no end', () async {
      final rig = _Rig();
      rig.answers['example.SignIn'] = (_) => (200, {'token': 'x'});
      await expectLater(
        rig.call('example.SignIn', auth: false),
        throwsA(isA<PluxException>()),
      );
      expect((await rig.calls.user()).signedIn, isFalse);
    });

    test('is renewed once before its end, however many calls wait', () async {
      final rig = _Rig();
      await rig.signIn();
      rig.answers['example.Renew'] = (_) async {
        await Future<void>.delayed(const Duration(milliseconds: 5));
        return (200, rig.grant());
      };
      rig.now = rig.now.add(const Duration(minutes: 3));
      await rig.call('example.List');
      expect(rig.passes.last['token'], 'token-1');
      rig.now = rig.now.add(const Duration(minutes: 1, seconds: 1));
      await Future.wait([for (var i = 0; i < 4; i++) rig.call('example.List')]);
      final renewals = rig.passes.where((p) => p['op'] == 'example.Renew');
      expect(renewals.single['token'], 'token-1');
      expect(rig.passes.reversed.take(4).map((p) => p['token']).toSet(), {
        'token-2',
      });
    });

    test('is renewed when the application says it ended, once', () async {
      final rig = _Rig();
      await rig.signIn();
      rig.answers['example.Renew'] = (_) => (200, rig.grant());
      rig.answers['example.List'] = (p) => p['token'] == 'token-1'
          ? (422, {'code': 'session_ended'})
          : (200, {'ok': true});
      expect((await rig.call('example.List')).json, {'ok': true});
      rig.answers['example.List'] = (_) => (422, {'code': 'session_ended'});
      final before = rig.passes.length;
      await expectLater(rig.call('example.List'), _fails(422));
      expect(rig.passes.length - before, 3);
    });

    test('ends when the application refuses to renew it', () async {
      final rig = _Rig();
      await rig.signIn();
      rig.answers['example.Renew'] = (_) => (422, {'code': 'gone'});
      rig.now = rig.now.add(const Duration(minutes: 10));
      await expectLater(
        rig.call('example.List'),
        throwsA(
          isA<DataFailure>()
              .having((f) => f.user?.signedIn, 'signed in', isFalse)
              .having((f) => f.user?.changed, 'changed', isTrue),
        ),
      );
      expect(rig.secrets.values, isEmpty);
    });

    test('stays when a renewal does not reach the application', () async {
      final rig = _Rig();
      await rig.signIn();
      rig.answers['example.Renew'] = (_) =>
          throw const DataFailure.unavailable('no network');
      rig.now = rig.now.add(const Duration(minutes: 10));
      await expectLater(rig.call('example.List'), throwsA(isA<DataFailure>()));
      expect((await rig.calls.user()).signedIn, isTrue);
    });

    test('ends here even if the application cannot be told', () async {
      final rig = _Rig();
      await rig.signIn();
      rig.answers['example.SignOut'] = (_) =>
          throw const DataFailure.unavailable('no network');
      await expectLater(
        rig.call('example.SignOut'),
        throwsA(
          isA<DataFailure>().having((f) => f.user?.changed, 'changed', isTrue),
        ),
      );
      expect(rig.secrets.values, isEmpty);
      await expectLater(rig.call('example.List'), _fails(401));
    });

    test('is not brought back by a renewal that was on its way', () async {
      final rig = _Rig();
      await rig.signIn();
      final answer = Completer<(int, _Json)>();
      rig.answers['example.Renew'] = (_) => answer.future;
      rig.now = rig.now.add(const Duration(minutes: 10));
      final list = rig.call('example.List');
      await pumpEventQueue();
      await rig.call('example.SignOut');
      answer.complete((200, rig.grant()));
      await list.then((_) {}, onError: (Object _) {});
      expect((await rig.calls.user()).signedIn, isFalse);
      expect(rig.secrets.values, isEmpty);
    });

    test('of another person or role says that it changed', () async {
      final rig = _Rig();
      await rig.signIn();
      expect((await rig.signIn()).user!.changed, isFalse);
      expect((await rig.signIn(role: 'merchant')).user!.changed, isTrue);
      expect(
        (await rig.signIn(person: 'p2', role: 'merchant')).user!.changed,
        isTrue,
      );
    });

    test(
      'lasts over a restart, without its token on any description',
      () async {
        final first = _Rig();
        await first.signIn();
        final second = _Rig(secrets: first.secrets);
        final user = await second.calls.user();
        expect((user.signedIn, user.role), (true, 'customer'));
        await second.call('example.List');
        expect(second.passes.single['token'], 'token-1');
      },
    );

    test('is renewed by the runtime alone', () async {
      final rig = _Rig();
      await rig.signIn();
      await expectLater(rig.call('example.Renew'), throwsA(isA<DataFailure>()));
      expect(rig.passes, hasLength(1));
    });
  });
}
