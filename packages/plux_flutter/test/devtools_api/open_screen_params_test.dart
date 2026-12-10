// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

// Studio's open-screen passes a parameter of a composite type (DEV-011,
// build log row 434): a dev command's parameters are text, and text of an
// object, list, map or money type is JSON there, converted strictly by the
// type. A deep link's text keeps the text-only rule (NAV-008).

import 'dart:convert';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/plux_flutter.dart';
import 'package:plux_flutter/src/devtools_api/dev_commands.dart';

import '../support/compile.dart';
import '../support/harness.dart';

const _ok = 'DEV_COMMAND_STATUS_OK';

String _uuid(int n) =>
    '01c0c450-6c00-7000-8f51-${n.toRadixString(16).padLeft(12, '0')}';

/// A page with a money and a list parameter.
final Map<String, Object?> _payPage = {
  'id': _uuid(1),
  'key': 'pay',
  'kind': 'page',
  'pageKind': 'screen',
  'route': 'pay',
  'schemaVersion': '1.0.0',
  'title': 'pay',
  'params': [
    {
      'id': _uuid(2),
      'name': 'amount',
      'type': 'money',
      'required': true,
      'mock': {'amount': '1.00', 'currency': 'EUR'},
    },
    {
      'id': _uuid(3),
      'name': 'counts',
      'type': 'list<int>',
      'required': true,
      'mock': [1],
    },
  ],
  'root': {
    'id': _uuid(4),
    'type': 'Text',
    'props': {
      'data': {
        r'$expr': '"pay " + string(params.amount) + " " + string(size(params.counts))',
      },
    },
  },
};

void main() {
  late Harness h;
  late GlobalKey<NavigatorState> navigator;
  late RuntimeDevCommands commands;

  setUp(() async {
    h = await Harness.create();
    navigator = GlobalKey();
  });
  tearDown(() => h.close());

  Future<void> start(WidgetTester tester) async {
    final bundles = await tester.runAsync(
      () => compileDocuments('routing', (dir) => addPage(dir, 'nav', _payPage)),
    );
    await tester.runAsync(
      () => h.startFrom(bundles!['']!, {
        'nav': bundles['nav']!,
      }, navigatorKey: navigator),
    );
    commands = RuntimeDevCommands(
      runtime: h.runtime,
      container: Plux.container,
    );
    await tester.pumpWidget(
      MaterialApp(
        navigatorKey: navigator,
        home: const PluxScope(child: Text('host')),
      ),
    );
    await settle(tester);
  }

  Future<Map<String, Object?>> open(
    WidgetTester tester,
    Map<String, String> params,
  ) async {
    final result = await tester.runAsync(
      () => commands.handle({
        'openScreen': {'route': 'pay', 'params': params},
      }),
    );
    await settle(tester);
    await tester.pumpAndSettle();
    return result!;
  }

  testWidgets(
    'openScreen passes a money and a list parameter as JSON text, converted strictly by the type [DEV-011] [NAV-007] (build log row 434)',
    (tester) async {
      await start(tester);
      final result = await open(tester, {
        'amount': jsonEncode({'amount': '39.00', 'currency': 'EUR'}),
        'counts': '[1, 2, 3]',
      });
      expect(result, {'status': _ok});
      expect(find.text('pay 39.00 EUR 3'), findsOneWidget);
      expect(
        h.errors.map((e) => e.code),
        isNot(contains(PluxErrorCode.routeParametersInvalid)),
      );

      // Strict: a field the type does not have is refused on entry.
      await open(tester, {
        'amount': jsonEncode({'amount': '1.00', 'currency': 'EUR', 'x': 1}),
        'counts': '[]',
      });
      expect(find.text('fallback PLX-4101'), findsOneWidget);
    },
  );

  testWidgets(
    'a deep link with the same text still refuses a composite parameter [NAV-008] [NAV-007] (build log row 434)',
    (tester) async {
      await start(tester);
      final link = Uri.https('routing.plux.dev', '/p/pay', {
        'amount': jsonEncode({'amount': '39.00', 'currency': 'EUR'}),
        'counts': '[1, 2, 3]',
      });
      final opened = Plux.handleDeepLink(link);
      await settle(tester);
      await tester.pumpAndSettle();
      expect(await opened, isTrue);
      expect(find.text('fallback PLX-4101'), findsOneWidget);
      expect(find.textContaining('pay '), findsNothing);
    },
  );
}
