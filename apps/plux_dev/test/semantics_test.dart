// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// A screen reader can activate what it reads in the Dev app (A11Y-001): a
/// node that replaces its subtree's semantics must pass the tap on.
library;

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_dev/src/apps_screen.dart';
import 'package:plux_dev/src/ui/number_picker.dart';
import 'package:plux_flutter/plux_flutter.dart';

void main() {
  testWidgets('[A11Y-001] [DEV-002] a number is picked by a semantics tap', (
    tester,
  ) async {
    final handle = tester.ensureSemantics();
    Future<int?>? picked;
    await tester.pumpWidget(
      MaterialApp(
        home: Builder(
          builder: (context) => TextButton(
            onPressed: () => picked = pickNumber(
              context,
              options: const [12, 42, 77],
              title: 'Pick the number shown in Studio',
              detail: 'Shop',
            ),
            child: const Text('ask'),
          ),
        ),
      ),
    );
    await tester.tap(find.text('ask'));
    await tester.pumpAndSettle();

    tester.semantics.tap(find.semantics.byLabel('Pick 42'));
    await tester.pumpAndSettle();

    expect(await picked, 42);
    handle.dispose();
  });

  testWidgets('[A11Y-001] [DEV-001] an app is opened by a semantics tap', (
    tester,
  ) async {
    final handle = tester.ensureSemantics();
    final opened = <String>[];
    await tester.pumpWidget(
      MaterialApp(
        home: AppsScreen(
          account: DevPhoneAccount(
            server: Uri.parse('https://plux.example.org'),
            phoneId: 'p1',
            userDisplay: 'Ada',
            organizationName: 'Acme',
          ),
          load: () async => const [
            DevPhoneApp(id: 'app_1', name: 'Shop', live: true),
          ],
          onOpen: (app) async => opened.add(app.id),
          onScan: () async {},
          onSignOut: () async {},
        ),
      ),
    );
    await tester.pump();
    await tester.pump();

    tester.semantics.tap(find.semantics.byLabel(RegExp('^Shop, ')));
    await tester.pump();

    expect(opened, ['app_1']);
    await tester.pumpWidget(const SizedBox());
    handle.dispose();
  });
}
