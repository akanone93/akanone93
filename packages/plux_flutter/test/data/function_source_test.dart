// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'dart:convert';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/src/actions/action_error.dart';
import 'package:plux_flutter/src/data/client.dart';
import 'package:plux_flutter/src/data/failure.dart';
import 'package:plux_flutter/src/data/spec.dart';
import 'package:plux_flutter/src/data/transport.dart';
import 'package:plux_flutter/src/errors/plux_exception.dart';
import 'package:plux_flutter/src/functions/engine.dart';
import 'package:plux_flutter/src/functions/invoke_function.dart';

final class _Server implements FunctionServer {
  final calls = <(String, int, String, String)>[];
  FunctionServerReply reply = FunctionServerOutput(
    utf8.encode('{"total":"2.50"}'),
  );

  @override
  Future<FunctionServerReply> invoke({
    required String function,
    required int version,
    required Uint8List input,
    required String idempotencyKey,
    String? userToken,
    bool attest = false,
    String challengeId = '',
    Uint8List? signature,
  }) async {
    calls.add((function, version, utf8.decode(input), idempotencyKey));
    return reply;
  }
}

final class _NoTransport implements DataTransport {
  @override
  Object? noSuchMethod(Invocation invocation) =>
      throw StateError('a function source sends no request of its own');
}

void main() {
  late _Server server;
  late List<Map<String, Object?>> records;
  var off = false;
  var sca = false;

  DataClient client() {
    final rt = FunctionRuntime(
      resolve: (plugin, name) => plugin == 'loans' && name == 'quote'
          ? ServerFunctionTarget(
              name: 'loans.quote',
              version: 3,
              requiresSca: sca,
            )
          : null,
      deviceEnabled: () => true,
      limits: () => const {},
      context: () => const PluxFunctionContext(
        app: 'a',
        environment: 'e',
        assuranceLevel: 'AL0',
      ),
      kvSnapshot: (_) async => const {},
      kvApply: (_, _, _) async {},
      server: server,
    );
    return DataClient(
      transport: _NoTransport(),
      auth: AuthSession(() => null),
      limits: () => DataLimits.of(const {}),
      environment: 'e',
      record: (name, {String? route, String? pluginKey, fields = const {}}) =>
          records.add({'name': name, ...fields}),
      report: (_) {},
      disabled: (_) => off,
      functions: (plugin, name, input) => loadFunction(rt, plugin, name, input),
    );
  }

  const spec = DataSourceSpec(
    id: 's',
    name: 'quote',
    kind: DataKind.function,
    type: 'json',
    function: 'quote',
  );
  DataCaller caller(String plugin) =>
      DataCaller(pluginKey: plugin, route: '/quote', domains: const <String>[]);
  Future<DataFailure> refused(String plugin) async {
    try {
      await client().load(spec, caller(plugin), const {});
    } on DataFailure catch (f) {
      return f;
    }
    fail('the load was not refused');
  }

  setUp(() {
    server = _Server();
    records = [];
    off = sca = false;
  });

  test('a source of kind function loads the output of a granted function '
      '[DAT-001] [FN-020]', () async {
    final out = await client().load(spec, caller('loans'), {'months': 12});
    expect(out, {'total': '2.50'});
    expect(server.calls, [('loans.quote', 3, '{"months":12}', '')]);
    expect(records.single, containsPair('result', 'ok'));
    expect(records.single, containsPair('kind', 'function'));
  });

  test('a plugin without the grant, a source that is switched off and a '
      'function that needs a confirmation call nothing [FN-012] [SEC-027] '
      '[DAT-001]', () async {
    expect(
      (await refused('other')).code,
      PluxErrorCode.functionCapabilityDenied,
    );
    off = true;
    expect((await refused('loans')).code, PluxErrorCode.dataSourceSwitchedOff);
    off = false;
    sca = true;
    expect((await refused('loans')).code, PluxErrorCode.actionsNotAvailable);
    expect(server.calls, isEmpty);
  });

  test('a business error keeps its code for the page [FN-022] '
      '[DAT-001]', () async {
    server.reply = const FunctionServerBusinessError(
      code: 'too_long',
      messageKey: 'quote.tooLong',
      params: {'max': 60},
    );
    final f = await refused('loans');
    expect((f.kind, f.errorCode), (ActionErrorKind.function, 'too_long'));
    expect(f.toActionError().messageKey, 'quote.tooLong');
  });
}
