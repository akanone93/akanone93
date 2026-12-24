// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'dart:convert';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/plux_flutter.dart';
import 'package:plux_flutter/src/actions/action_error.dart';
import 'package:plux_flutter/src/actions/engine.dart';
import 'package:plux_flutter/src/actions/graph.dart';
import 'package:plux_flutter/src/actions/handlers.dart';
import 'package:plux_flutter/src/actions/run.dart';
import 'package:plux_flutter/src/actions/send_sms.dart';
import 'package:plux_flutter/src/data/client.dart' show AuthSession;
import 'package:plux_flutter/src/data/failure.dart';
import 'package:plux_flutter/src/pxl/types.dart';

import 'engine_test.dart' show FakeNavigator, id, input, lit;

const _number = '+251911234567';

final class _Server implements SmsServer {
  _Server([this.failure]);

  final DataFailure? failure;
  final sent = <({String template, String params, String to, String key})>[];

  @override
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
    if (failure != null) throw failure!;
    sent.add((
      template: template,
      params: utf8.decode(params),
      to: to,
      key: idempotencyKey,
    ));
  }
}

/// Runs one `sendSms` step and completes with its failure, or null.
Future<ActionError?> _send(
  _Server server, {
  List<String> messaging = const [smsCapability],
  Map<String, Object?> params = const {'amount': 5},
  String? to,
  Set<int> redact = const {},
  bool sensitiveDeclared = false,
}) async {
  final rt = SmsRuntime(
    resolve: (plugin, template) => SmsTarget(
      pluginVersion: 3,
      messaging: messaging,
      params: [
        SmsParam(
          'amount',
          const PxlType(PxlKind.int),
          required: true,
          sensitive: sensitiveDeclared,
        ),
      ],
    ),
    locale: () => 'am-ET',
    server: server,
    auth: AuthSession(() => null),
  );
  final host = ActionHost(
    context: StepContext(
      navigator: FakeNavigator(),
      emit: (_, _) {},
      nativeActions: const NoNativeActions(),
      services: {SmsRuntime: rt},
    ),
    limits: ActionLimits.of(const {}),
    report: (_) {},
    record: (name, {fields = const {}, route = '', pluginKey = ''}) {},
    route: 'r',
    pluginKey: 'shop',
  );
  addTearDown(host.dispose);
  final result = await host.start(
    ActionGraph(
      id: 'g',
      steps: [
        GraphStep(
          id: 'sms',
          action: id('sendSms'),
          inputs: {
            input('sendSms', 'template'): lit('receipt'),
            input('sendSms', 'params'): lit(params),
            if (to != null) input('sendSms', 'to'): lit(to),
          },
          redact: redact,
        ),
      ],
    ),
    roots: () => const {},
    key: 'k',
  );
  return result!.error;
}

void main() {
  test('a declared template is sent by its key and typed parameters, never a '
      'text [CHN-027]', () async {
    final server = _Server();
    expect(await _send(server), isNull);
    expect(server.sent.single.template, 'receipt');
    expect(server.sent.single.params, '{"amount":5}');
    expect(server.sent.single.to, '');
    expect(server.sent.single.key, isNotEmpty);
  });

  test('another recipient needs sms.anyRecipient [CHN-027]', () async {
    final server = _Server();
    final refused = await _send(server, to: _number);
    expect(refused!.code, PluxErrorCode.smsNotAllowed);
    expect(refused.message, isNot(contains(_number)));
    expect(server.sent, isEmpty);
    expect(
      await _send(
        server,
        to: _number,
        messaging: const [smsCapability, smsAnyRecipientCapability],
      ),
      isNull,
    );
    expect(server.sent.single.to, _number);
  });

  for (final (name, run, code) in [
    (
      'a plugin without the capability',
      (_Server s) => _send(s, messaging: const []),
      PluxErrorCode.smsNotAllowed,
    ),
    (
      'an input that reads a sensitive value',
      (_Server s) => _send(s, redact: {input('sendSms', 'params')}),
      PluxErrorCode.smsNotAllowed,
    ),
    (
      'a parameter declared sensitive',
      (_Server s) => _send(s, sensitiveDeclared: true),
      PluxErrorCode.smsNotAllowed,
    ),
    (
      'a missing parameter',
      (_Server s) => _send(s, params: const {}),
      PluxErrorCode.actionValueInvalid,
    ),
    (
      'a parameter of another type',
      (_Server s) => _send(s, params: const {'amount': 'five'}),
      PluxErrorCode.actionValueInvalid,
    ),
    (
      'an undeclared parameter',
      (_Server s) => _send(s, params: const {'amount': 5, 'other': 1}),
      PluxErrorCode.actionValueInvalid,
    ),
  ]) {
    test('$name sends nothing [CHN-027]', () async {
      final server = _Server();
      expect((await run(server))!.code, code);
      expect(server.sent, isEmpty);
    });
  }

  for (final (name, failure) in [
    (
      'offline',
      DataFailure(
        ActionErrorKind.network,
        PluxErrorCode.dataNetworkFailed,
        'no answer',
      ),
    ),
    (
      'a refusal of the server',
      DataFailure(
        ActionErrorKind.permission,
        PluxErrorCode.smsNotAllowed,
        'refused',
      ),
    ),
  ]) {
    test('$name reaches the step error [CHN-027]', () async {
      final error = await _send(_Server(failure));
      expect(error!.code, failure.code);
      expect(error.kind, failure.kind);
    });
  }
}
