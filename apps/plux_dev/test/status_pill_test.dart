// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'package:flutter/material.dart';
import 'package:flutter/semantics.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_dev/dev.dart';
import 'package:plux_flutter/plux_flutter.dart';

void main() {
  testWidgets(
    '[DEV-020] the status button is its own accessible button, the size of the pill',
    (tester) async {
      final semantics = tester.ensureSemantics();
      var taps = 0;
      // Placed as the run screen places it: over a full-screen stack, at the
      // top end.
      await tester.pumpWidget(
        MaterialApp(
          home: Stack(
            children: [
              const Positioned.fill(child: ColoredBox(color: Colors.white)),
              PositionedDirectional(
                end: 12,
                top: 8,
                child: StatusPill(
                  key: const Key('dev-button'),
                  state: DevLinkState.live,
                  translucent: true,
                  onTap: () => taps++,
                ),
              ),
            ],
          ),
        ),
      );
      final pill = find.byKey(const Key('dev-button'));
      final node = tester.getSemantics(pill);
      // A screen reader frames the pill, not the whole screen behind it.
      expect(node.rect.size, tester.getSize(pill));
      expect(node.label, 'Connection: Live');
      expect(node.flagsCollection.isButton, isTrue);
      // And activating it does what a tap does.
      expect(node.getSemanticsData().hasAction(SemanticsAction.tap), isTrue);
      tester.binding.pipelineOwner.semanticsOwner!.performAction(
        node.id,
        SemanticsAction.tap,
      );
      await tester.pump();
      expect(taps, 1);
      semantics.dispose();
    },
  );
}
