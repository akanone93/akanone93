// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'dart:async';

import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/src/actions/action_error.dart';
import 'package:plux_flutter/src/errors/plux_exception.dart';
import 'package:plux_flutter/src/mini/host_function.dart';
import 'package:plux_flutter/src/mini/value_schema.dart';

const _pay = <String, Object?>{
  'type': 'object',
  'required': ['amount'],
  'properties': {
    'amount': {'type': 'integer', 'minimum': 1, 'maximum': 100},
    'note': {'type': 'string', 'maxLength': 5},
    'kind': {
      'enum': ['a', 'b'],
    },
    'tags': {
      'type': 'array',
      'maxItems': 2,
      'items': {'type': 'string'},
    },
  },
};
const _done = <String, Object?>{
  'type': 'object',
  'required': ['ok'],
  'properties': {
    'ok': {'type': 'boolean'},
  },
};

void main() {
  late List<PluxHostCall> reached;
  late DateTime now;
  var allowed = true;
  Object? answer;

  HostFunctionGate gate({
    int calls = 100,
    Future<bool> Function(String, String)? allows,
    Future<Object?> Function(Widget Function(BuildContext))? present,
  }) => HostFunctionGate(
    miniApp: 'app_alpha',
    miniAppName: 'Alpha',
    functions: {
      'pay': PluxHostFunction(
        input: _pay,
        output: _done,
        permission: 'payments',
        calls: calls,
        handler: (c) {
          reached.add(c);
          return answer;
        },
      ),
      'consent': PluxHostFunction.presents(
        input: const {'type': 'object'},
        output: _done,
        page: (_) => const SizedBox(),
      ),
    },
    allows: allows ?? (name, permission) async => allowed,
    present: present ?? (_) async => null,
    clock: () => now,
  );

  Future<ActionError> refused(Future<Object?> call) async {
    try {
      await call;
    } on ActionError catch (e) {
      return e;
    }
    fail('the call was not refused');
  }

  setUp(() {
    reached = [];
    now = DateTime.utc(2027);
    allowed = true;
    answer = {'ok': true};
  });

  test('a valid call reaches the host with the name of the caller '
      '[HST-020]', () async {
    expect(await gate().call('pay', {'amount': 5, 'note': 'x'}), {'ok': true});
    expect(reached.single.miniApp, 'app_alpha');
    expect(reached.single.miniAppName, 'Alpha');
    expect(reached.single.input, {'amount': 5, 'note': 'x'});
  });

  test('an unregistered function, a wrong input and a missing permission '
      'reach nothing [HST-020]', () async {
    expect(
      (await refused(gate().call('steal', {}))).code,
      PluxErrorCode.nativeActionNotRegistered,
    );
    for (final input in <Map<String, Object?>>[
      {},
      {'amount': 0},
      {'amount': 101},
      {'amount': 1.5},
      {'amount': '5'},
      {'amount': 5, 'note': 'too long'},
      {'amount': 5, 'kind': 'c'},
      {
        'amount': 5,
        'tags': ['a', 'b', 'c'],
      },
      {
        'amount': 5,
        'tags': [1],
      },
      {'amount': 5, 'other': 1},
    ]) {
      expect(
        (await refused(gate().call('pay', input))).kind,
        ActionErrorKind.validation,
        reason: '$input',
      );
    }
    allowed = false;
    final denied = await refused(gate().call('pay', {'amount': 5}));
    expect(denied.kind, ActionErrorKind.permission);
    expect(reached, isEmpty);
  });

  test('calls above the rate are refused, wrong ones count too, and time '
      'opens the function again [HST-020]', () async {
    final g = gate(calls: 2);
    await g.call('pay', {'amount': 5});
    await refused(g.call('pay', {}));
    expect(
      (await refused(g.call('pay', {'amount': 5}))).code,
      PluxErrorCode.functionRateLimited,
    );
    expect(reached, hasLength(1));
    now = now.add(const Duration(minutes: 1));
    await g.call('pay', {'amount': 5});
    expect(reached, hasLength(2));
  });

  test('an answer outside of its schema stays with the host '
      '[HST-020]', () async {
    answer = {'ok': true, 'secret': 'of the host'};
    final e = await refused(gate().call('pay', {'amount': 5}));
    expect(e.code, PluxErrorCode.hostCodeFailed);
    expect(e.message, isNot(contains('of the host')));
  });

  test('a page that is closed cancels, and a closed mini app gets no '
      'answer [HST-020]', () async {
    expect(
      (await refused(gate().call('consent', {}))).kind,
      ActionErrorKind.cancelled,
    );
    final asked = Completer<bool>();
    final g = gate(allows: (_, _) => asked.future);
    final call = refused(g.call('pay', {'amount': 5}));
    g.close();
    asked.complete(true);
    expect((await call).kind, ActionErrorKind.cancelled);
    expect(reached, isEmpty);
    expect(
      (await refused(g.call('pay', {'amount': 5}))).kind,
      ActionErrorKind.cancelled,
    );
  });

  test('a schema that cannot be checked in full is refused at the '
      'registration [HST-020]', () {
    for (final s in <Map<String, Object?>>[
      {},
      {'type': 'text'},
      {'type': 'string', 'pattern': '^a'},
      {'type': 'object', 'additionalProperties': true},
      {
        'type': 'object',
        'properties': {
          'a': {'format': 'date'},
        },
      },
    ]) {
      expect(() => ValueSchema(s), throwsArgumentError, reason: '$s');
    }
  });
}
