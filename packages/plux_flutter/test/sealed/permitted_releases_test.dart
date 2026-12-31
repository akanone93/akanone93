// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/src/data/gateway.dart';
import 'package:plux_flutter/src/errors/plux_exception.dart';
import 'package:plux_flutter/src/sealed/application_calls.dart';
import 'package:plux_flutter/src/sealed/application_security.dart';
import 'package:plux_flutter/src/store/kv_store.dart' show SecretStore;
import 'package:plux_flutter/src/sync/api_client.dart' show GatewayReply;

typedef _Json = Map<String, Object?>;

final _vectors = jsonDecode(
  File('../../schema/testdata/sealed/vectors.json').readAsStringSync(),
) as _Json;

String _compact(Object? statement) {
  final m = statement! as _Json;
  String part(List<int> b) => base64Url.encode(b).replaceAll('=', '');
  return [
    part(utf8.encode(m['header']! as String)),
    part(utf8.encode(m['payload']! as String)),
    part(base64Decode(m['signature']! as String)),
  ].join('.');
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

void main() {
  final document = _vectors['keyDocument']! as _Json;
  final lists = _vectors['releaseList']! as _Json;
  final [plugin, hash] = (lists['permits']! as List).cast<String>();
  late _Secrets secrets;
  late List<GatewayRequest> asked;

  ApplicationCalls calls({bool named = true}) => ApplicationCalls(
    security: PluxApplicationSecurity(
      application: 'app_example',
      label: 'example',
      environment: 'test',
      roots: (document['roots']! as _Json).cast(),
      keysPath: '/keys',
      permittedReleases: named
          ? const PluxPermittedReleases(upstream: 'bank', path: '/releases')
          : null,
    ),
    appVersion: '1',
    secrets: secrets,
    clock: () => DateTime.fromMillisecondsSinceEpoch(document['now']! as int),
  );

  Future<GatewayReply> Function(GatewayRequest) answer(
    Object? list, {
    int status = 200,
  }) => (r) async {
    asked.add(r);
    return GatewayReply(
      status: status,
      headers: const {},
      body: utf8.encode(_compact(list)),
    );
  };

  final notPermitted = throwsA(
    isA<PluxException>().having(
      (e) => e.code,
      'code',
      PluxErrorCode.releaseNotPermitted,
    ),
  );

  setUp(() {
    secrets = _Secrets();
    asked = [];
  });

  test('a release is installed when each of its plugins is on the list '
      '[SEC-036]', () async {
    await calls().permit({plugin: hash}, answer(lists['accepted']));
    expect((asked.single.upstream, asked.single.path), ('bank', '/releases'));
    expect(secrets.values.values, ['8']);
    await expectLater(
      calls().permit({plugin: hash, 'other': hash}, answer(lists['accepted'])),
      notPermitted,
    );
  });

  test('no list, a refused one and an older one hold the release back '
      '[SEC-036]', () async {
    await expectLater(
      calls().permit({plugin: hash}, answer(lists['accepted'], status: 503)),
      notPermitted,
    );
    final stranger = (lists['refused']! as List).first as _Json;
    await expectLater(
      calls().permit({plugin: hash}, answer(stranger['document'])),
      notPermitted,
    );
    secrets.values['application-releases.app_example.test'] = '9';
    await expectLater(
      calls().permit({plugin: hash}, answer(lists['accepted'])),
      notPermitted,
    );
  });

  test('without a named list nothing is asked [SEC-036]', () async {
    await calls(named: false).permit({plugin: hash}, answer(null));
    expect(asked, isEmpty);
  });
}
