// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

// What the data client passes on for a direct or sealed source, and what it
// refuses before anything is sent.
// Verifies: SEC-033.
library;

import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/plux_flutter.dart'
    show PluxErrorCode, PluxTransport;
import 'package:plux_flutter/src/data/client.dart';
import 'package:plux_flutter/src/data/failure.dart';
import 'package:plux_flutter/src/data/gateway.dart';
import 'package:plux_flutter/src/data/spec.dart';
import 'package:plux_flutter/src/data/transport.dart';

const _limits = DataLimits(
  uploadSize: 4096,
  downloadSize: 4096,
  requestSize: 4096,
  responseSize: 4096,
  requestTimeout: Duration(seconds: 5),
  pageSize: 4096,
  cacheBytes: 4096,
  cacheEntries: 4096,
  streamMessageSize: 4096,
  streamsOpen: 4096,
  streamBackoffMin: Duration(seconds: 5),
  streamBackoffMax: Duration(seconds: 5),
  outboxEntries: 4096,
  outboxBytes: 4096,
  outboxBackoffMin: Duration(seconds: 5),
  outboxBackoffMax: Duration(seconds: 5),
);

final class _Gateway implements GatewayTransport {
  final seen = <GatewayRequest>[];
  final routes = <GatewayRouteRequest>[];
  @override
  Future<DataResponse> call(GatewayRequest request) async {
    seen.add(request);
    return const DataResponse(200, {'ok': true}, 2);
  }

  @override
  Future<GatewayRoute> route(GatewayRouteRequest request) async {
    routes.add(request);
    return GatewayRoute(Uri.parse('https://plux.example/x'), const {});
  }
}

final class _NoTransport implements DataTransport {
  @override
  Object? noSuchMethod(Invocation i) => throw StateError('nothing goes out');
}

DataSourceSpec _source({
  PluxTransport transport = PluxTransport.sealed,
  bool auth = false,
  DataKind kind = DataKind.rest,
  Map<String, OperationSpec> operations = const {},
}) => DataSourceSpec(
  id: 'id',
  name: 'accounts',
  kind: kind,
  type: 'json',
  transport: transport,
  call: 'example.List',
  auth: auth,
  path: transport == PluxTransport.mapped ? '/list' : '',
  operations: operations,
);

void main() {
  final caller = DataCaller(
    pluginKey: 'home',
    domains: const [],
    digest: 'ff',
    language: () => 'am',
  );
  (DataClient, _Gateway, List<Object>) rig({
    PluxTransport least = PluxTransport.mapped,
  }) {
    final gateway = _Gateway();
    final reports = <Object>[];
    return (
      DataClient(
        transport: _NoTransport(),
        auth: AuthSession(() => null),
        limits: () => _limits,
        environment: 'test',
        record: (_, {route = '', pluginKey = '', fields = const {}}) {},
        report: reports.add,
        gateway: gateway,
        minimumTransport: () => least,
      ),
      gateway,
      reports,
    );
  }

  Matcher fails(PluxErrorCode code) =>
      throwsA(isA<DataFailure>().having((f) => f.code, 'code', code));

  test('all parameters are content, and none stands beside it', () async {
    final (client, gateway, _) = rig();
    await client.load(_source(), caller, {'q': 'x'}, page: {'token': 'y'});
    final r = gateway.seen.single;
    expect((r.method, r.path, r.headers['x']), ('POST', '/', null));
    expect(jsonDecode(utf8.decode(r.body!)), {'q': 'x', 'token': 'y'});
    final a = r.application!;
    expect(
      (a.name, a.sealed, a.language, a.plugin, a.digest),
      ('example.List', true, 'am', 'home', 'ff'),
    );
  });

  test('an operation has its own way and name', () async {
    final (client, gateway, _) = rig();
    const op = OperationSpec(
      name: 'add',
      auth: false,
      transport: PluxTransport.direct,
      call: 'example.Add',
    );
    await client.call(_source(operations: {'add': op}), op, caller, {});
    final a = gateway.seen.single.application!;
    expect((a.name, a.sealed), ('example.Add', false));
  });

  test('a weaker way than the lowest allowed is refused', () async {
    for (final way in [PluxTransport.mapped, PluxTransport.direct]) {
      final (client, gateway, reports) = rig(least: PluxTransport.sealed);
      await expectLater(
        client.load(_source(transport: way), caller, {}),
        fails(PluxErrorCode.transportTooWeak),
      );
      expect(gateway.seen, isEmpty);
      expect(reports, hasLength(1));
    }
  });

  test('a call that needs a user asks for the session in its pass, never for '
      'the token of the host', () async {
    final (client, gateway, _) = rig();
    await client.load(_source(auth: true), caller, {});
    expect(gateway.seen.single.application!.withSession, isTrue);
    expect(gateway.seen.single.userToken, isNull);
    await client.load(_source(), caller, {});
    expect(gateway.seen.last.application!.withSession, isFalse);
  });

  test('a stream passes its parameters on, and only sse can', () async {
    final (client, gateway, _) = rig();
    await client.streamRequest(
      _source(kind: DataKind.sse),
      caller,
      {'q': 1},
      lastEventId: '7',
      afresh: true,
    );
    final r = gateway.routes.single;
    expect((r.method, r.path, r.operation, r.plugin), ('POST', '/', '', ''));
    expect(utf8.decode(r.content!), '{"q":1}');
    expect((r.application!.sealed, r.afresh), (true, true));
    await expectLater(
      client.streamRequest(_source(kind: DataKind.webSocket), caller, {}),
      fails(PluxErrorCode.dataSourceUnavailable),
    );
    expect(r.application!.withSession, isFalse);
    await client.streamRequest(
      _source(kind: DataKind.sse, auth: true),
      caller,
      {},
    );
    expect(gateway.routes.last.application!.withSession, isTrue);
    expect(gateway.routes, hasLength(2));
  });
}
