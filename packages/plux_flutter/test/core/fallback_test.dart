// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/plux_flutter.dart';
import 'package:plux_flutter/src/l10n/runtime_strings.dart';

const _error = PluxException(PluxErrorCode.routeNotFound, 'secret detail');

Map<String, String> _german() {
  final json = jsonDecode(
    File('../../schema/l10n/plux/de.json').readAsStringSync(),
  ) as Map<String, Object?>;
  return {for (final e in json.entries) e.key: e.value! as String};
}

void main() {
  // Verifies: RT-020, I18N-004.
  testWidgets('the default fallback shows the localized message as text '
      'under the icon, never the error message [RT-020] [I18N-004]', (
    tester,
  ) async {
    final semantics = tester.ensureSemantics();
    await tester.pumpWidget(
      MaterialApp(
        home: PluxRuntimeStringsScope(
          strings: RuntimeStrings(_german()),
          child: const PluxDefaultFallback(_error),
        ),
      ),
    );
    expect(find.text('Inhalt nicht verfügbar'), findsOneWidget);
    expect(find.text(_error.code.id), findsOneWidget, reason: 'debug builds');
    expect(find.textContaining('secret'), findsNothing);
    expect(find.bySemanticsLabel('Inhalt nicht verfügbar'), findsOneWidget);
    expect(find.byType(TextButton), findsNothing, reason: 'not a route');
    semantics.dispose();
  });

  // Verifies: RT-020.
  testWidgets('a fallback that fills a route that can be popped offers a back '
      'button [RT-020]', (tester) async {
    final key = GlobalKey<NavigatorState>();
    await tester.pumpWidget(
      MaterialApp(navigatorKey: key, home: const Text('home')),
    );
    unawaited(
      key.currentState!.push(
        MaterialPageRoute<void>(
          builder: (_) => const PluxDefaultFallback(_error),
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(find.text('Content unavailable'), findsOneWidget);
    final context = tester.element(find.byType(PluxDefaultFallback));
    final back = MaterialLocalizations.of(context).backButtonTooltip;
    expect(find.text(back), findsOneWidget);
    await tester.tap(find.text(back));
    await tester.pumpAndSettle();
    expect(find.byType(PluxDefaultFallback), findsNothing);
    expect(find.text('home'), findsOneWidget);
  });
}
