// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'dart:convert';

import 'package:flutter/cupertino.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

// Build log row 426, ADR-0120: Flutter's Cupertino widgets draw their
// icons (the navigation bar's back chevron) from the font of the
// `cupertino_icons` package. `plux_flutter` depends on the package, so every
// host bundles the font and the glyph never falls back to a system font.
void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  test(
    'the Cupertino icon font is bundled for a host of plux_flutter',
    () async {
      final font = await rootBundle.load(
        'packages/cupertino_icons/assets/CupertinoIcons.ttf',
      );
      expect(font.lengthInBytes, greaterThan(1000));

      final manifest = jsonDecode(
        await rootBundle.loadString('FontManifest.json'),
      ) as List<dynamic>;
      final families = manifest
          .map((dynamic e) => (e as Map<String, dynamic>)['family'])
          .toList();
      expect(families, contains('packages/cupertino_icons/CupertinoIcons'));
    },
  );

  testWidgets('the Cupertino back chevron names the bundled font', (
    tester,
  ) async {
    await tester.pumpWidget(
      CupertinoApp(
        home: Builder(
          builder: (context) => CupertinoButton(
            onPressed: () => Navigator.of(context).push(
              CupertinoPageRoute<void>(
                builder: (_) => const CupertinoPageScaffold(
                  navigationBar: CupertinoNavigationBar(),
                  child: SizedBox(),
                ),
              ),
            ),
            child: const Text('open'),
          ),
        ),
      ),
    );
    await tester.tap(find.text('open'));
    await tester.pumpAndSettle();
    const family = 'packages/cupertino_icons/CupertinoIcons';
    var chevrons = 0;
    for (final w in tester.widgetList<RichText>(find.byType(RichText))) {
      w.text.visitChildren((span) {
        if (span.style?.fontFamily == family) chevrons++;
        return true;
      });
    }
    expect(chevrons, 1);
  });
}
