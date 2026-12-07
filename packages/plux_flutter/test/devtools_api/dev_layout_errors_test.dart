// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/plux_flutter.dart';
import 'package:plux_flutter/src/devtools_api/dev_nodes.dart';

import '../support/harness.dart';

/// A column whose flexible child sits under an unbounded height: debug
/// Flutter refuses its layout ("non-zero flex but incoming height
/// constraints are unbounded"), as on Apply Register's pt-pitch.
Widget _unboundedFlex() => const SingleChildScrollView(
  child: Column(
    children: [Flexible(fit: FlexFit.tight, child: Text('plan'))],
  ),
);

/// The layout errors Flutter reports while [tester] pumps [child].
Future<List<FlutterErrorDetails>> _layoutErrors(
  WidgetTester tester,
  Widget child,
) async {
  final errors = <FlutterErrorDetails>[];
  final previous = FlutterError.onError;
  FlutterError.onError = errors.add;
  try {
    await tester.pumpWidget(
      Directionality(textDirection: TextDirection.ltr, child: child),
    );
  } finally {
    FlutterError.onError = previous;
  }
  return errors;
}

void main() {
  final g = Harness.goldens;
  late Harness h;

  setUp(() async => h = await Harness.create());
  tearDown(() => h.close());

  testWidgets(
    'a layout error inside a node reaches the dev stream as PLX-4001 with '
    'the node path [DEV-020] [RT-020] (build log row 390)',
    (tester) async {
      await tester.runAsync(
        () => h.startFrom(g.bundles['features/features.pxb']!, const {}),
      );
      final host = DevNodeHost();
      addTearDown(host.dispose);
      const info = DevNodeInfo(
        section: '01a2d833-399a-730d-b863-98ca3a3749a6',
        index: 7,
        path: 'pt-pitch/7',
        widget: 'Flex',
      );
      final errors = await _layoutErrors(
        tester,
        DevNodeScope(
          host: host,
          child: DevNodeMarker(host: host, info: info, child: _unboundedFlex()),
        ),
      );
      expect(errors, isNotEmpty, reason: 'the layout fails in debug Flutter');

      final before = Plux.diagnostics.log.value.length;
      expect(Plux.reportFlutterError(errors.first), isTrue);
      final problem = Plux.diagnostics.log.value.skip(before).single.error;
      expect(problem.code, PluxErrorCode.nodeBuildFailed);
      expect(problem.details['node'], 'pt-pitch/7');
      expect(problem.message, contains('non-zero flex'));
    },
  );

  testWidgets(
    'a layout error outside every node is left to the host [RT-020]',
    (tester) async {
      await tester.runAsync(
        () => h.startFrom(g.bundles['features/features.pxb']!, const {}),
      );
      final errors = await _layoutErrors(tester, _unboundedFlex());
      expect(errors, isNotEmpty);

      final before = Plux.diagnostics.log.value.length;
      expect(Plux.reportFlutterError(errors.first), isFalse);
      expect(Plux.diagnostics.log.value, hasLength(before));
    },
  );
}
