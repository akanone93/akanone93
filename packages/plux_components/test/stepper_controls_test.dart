// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_components/src/ids.dart';
import 'package:plux_components/src/scrolling.dart';
import 'package:plux_flutter/plux_flutter.dart';

/// A Stepper node whose props are given by permanent ID; it handles every
/// event and records the ones fired.
final class _Node implements NodeContext {
  _Node(this.context, this.props);

  @override
  final BuildContext context;
  final Map<int, Object?> props;
  final fired = <(int, Object?)>[];

  @override
  TextDirection get textDirection => TextDirection.ltr;

  @override
  Object? prop(int id) => props[id];

  @override
  T? decode<T>(int id, T? Function(Decoding d, Object? v) decoder) {
    final v = props[id];
    return v == null ? null : decoder(this, v);
  }

  @override
  List<Widget> children() => const [Text('content one'), Text('content two')];

  @override
  bool handles(int id) => true;

  @override
  void fire(int id, [Object? payload]) => fired.add((id, payload));

  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

void main() {
  final ids = componentIds['Stepper']!;

  Future<_Node> build(
    WidgetTester tester, {
    Object? controls,
    String type = 'vertical',
    double textScale = 1,
  }) async {
    late _Node node;
    await tester.pumpWidget(
      MaterialApp(
        builder: (context, child) => MediaQuery(
          data: MediaQuery.of(context)
              .copyWith(textScaler: TextScaler.linear(textScale)),
          child: child!,
        ),
        home: Scaffold(
          body: Builder(
            builder: (context) {
              node = _Node(context, {
                ids.p('steps'): [
                  {'title': 'One'},
                  {'title': 'Two'},
                ],
                ids.p('type'): type,
                ids.p('controls'): ?controls,
              });
              return scrollingBuilders[PluxComponentIds.stepper]!(node);
            },
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();
    return node;
  }

  // Verifies: WGT-020.
  testWidgets('a Stepper shows Continue and Cancel by default, and they fire '
      'onStepContinue and onStepCancel [WGT-020]', (tester) async {
    for (final controls in [null, 'default', 1]) {
      final node = await build(tester, controls: controls);
      // A vertical Stepper keeps every step's controls in the tree (each
      // step's AnimatedCrossFade holds them); the open step's come first.
      expect(find.text('Continue'), findsWidgets, reason: '$controls');
      expect(find.text('Cancel'), findsWidgets, reason: '$controls');
      await tester.tap(find.text('Continue').first);
      await tester.tap(find.text('Cancel').first);
      expect(node.fired, [
        (ids.e('onStepContinue'), null),
        (ids.e('onStepCancel'), null),
      ]);
    }
  });

  // Verifies: WGT-020.
  testWidgets('a Stepper with controls none draws no Continue or Cancel; its '
      'steps still open and take taps [WGT-020] (build log row 489)', (
    tester,
  ) async {
    for (final type in ['vertical', 'horizontal']) {
      for (final controls in ['none', 2]) {
        final node = await build(tester, controls: controls, type: type);
        final why = '$type, $controls';
        expect(find.text('Continue'), findsNothing, reason: why);
        expect(find.text('Cancel'), findsNothing, reason: why);
        expect(find.byType(TextButton), findsNothing, reason: why);
        expect(find.text('content one'), findsOneWidget, reason: why);
        await tester.tap(find.text('Two'));
        expect(node.fired, [(ids.e('onStepTapped'), 1)], reason: why);
      }
    }
  });

  // Verifies: WGT-020, A11Y-005.
  testWidgets('a Stepper number fits its circle at 200 % text size; at 100 % '
      'the circle keeps Flutter\'s 24 pixels [WGT-020, A11Y-005] '
      '(build log row 516)', (tester) async {
    for (final type in ['vertical', 'horizontal']) {
      for (final scale in [1.0, 2.0]) {
        await build(tester, type: type, textScale: scale);
        for (final number in ['1', '2']) {
          final why = '$type, $scale, $number';
          final circle = tester.getRect(
            find.ancestor(
              of: find.text(number),
              matching: find.byType(AnimatedContainer),
            ),
          );
          final text = tester.getRect(find.text(number));
          expect(circle.size, Size.square(24 * scale), reason: why);
          for (final corner in [text.topLeft, text.bottomRight]) {
            expect(
              (corner - circle.center).distance,
              lessThanOrEqualTo(circle.width / 2),
              reason: why,
            );
          }
        }
      }
    }
  });
}
