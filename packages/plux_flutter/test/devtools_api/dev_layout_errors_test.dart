// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'package:flutter/material.dart';
import 'package:flutter/scheduler.dart';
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

/// The errors Flutter reports while [tester] pumps a frame whose
/// post-frame callback throws [thrown], as a Scrollbar's check of its
/// controller does (build log row 471): the error's information names no
/// render object.
Future<List<FlutterErrorDetails>> _postFrameErrors(
  WidgetTester tester,
  Object Function() thrown,
) async {
  final errors = <FlutterErrorDetails>[];
  final previous = FlutterError.onError;
  FlutterError.onError = errors.add;
  try {
    SchedulerBinding.instance.addPostFrameCallback(
      (_) => Error.throwWithStackTrace(thrown(), StackTrace.current),
    );
    tester.binding.scheduleFrame();
    await tester.pump();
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
    'a layout error in a node of a component is placed at the instance of '
    'the component on the page, which the source map names [DEV-020] '
    '[CMP-041] (build log row 500)',
    (tester) async {
      await tester.runAsync(
        () => h.startFrom(g.bundles['features/features.pxb']!, const {}),
      );
      const page = '01a2d833-399a-730d-b863-98ca3a3749a6';
      const card = '01a218d7-cb2d-7c04-90ba-72fc7a72c1ca';
      // As a dev bundle's source map: it names the nodes of the page only.
      final host = DevNodeHost(
        sourceMap: (section, index) => section == page
            ? '/pages/$page/root/slots/body/children/$index'
            : null,
      );
      addTearDown(host.dispose);
      final errors = await _layoutErrors(
        tester,
        DevNodeScope(
          host: host,
          child: DevNodeMarker(
            host: host,
            info: const DevNodeInfo(
              section: page,
              index: 11,
              path: 'home/11',
              widget: '',
            ),
            child: DevNodeMarker(
              host: host,
              info: const DevNodeInfo(
                section: card,
                index: 2,
                path: 'home/11/$card/2',
                widget: 'Flex',
              ),
              child: _unboundedFlex(),
            ),
          ),
        ),
      );
      expect(errors, isNotEmpty);

      final before = Plux.diagnostics.log.value.length;
      expect(Plux.reportFlutterError(errors.first), isTrue);
      final problem = Plux.diagnostics.log.value.skip(before).single.error;
      expect(problem.details['node'], 'home/11/$card/2');
      expect(
        problem.details['docPath'],
        '/pages/$page/root/slots/body/children/11',
      );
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

  /// Shows the gallery's text page, so a route is on screen.
  Future<void> showText(WidgetTester tester) async {
    await tester.runAsync(
      () => h.startFrom(g.bundles['widgets/widgets.pxb']!, {
        'gallery': g.bundles['widgets/gallery.pxb']!,
      }),
    );
    await tester.pumpWidget(
      const MaterialApp(home: PluxScope(child: PluxView('text'))),
    );
    await settle(tester);
  }

  List<PluxException> problemsSince(int before) => [
    for (final d in Plux.diagnostics.log.value.skip(before)) d.error,
  ];

  testWidgets(
    'an error that names no render object reaches the dev stream once, as '
    'PLX-4001 with the route on screen [DEV-020] [RT-020] (build log row '
    '471)',
    (tester) async {
      await showText(tester);
      final errors = await _postFrameErrors(
        tester,
        () => FlutterError(
          "The Scrollbar's ScrollController has no ScrollPosition attached.",
        ),
      );
      expect(errors, hasLength(1));

      final before = Plux.diagnostics.log.value.length;
      expect(
        Plux.reportFlutterError(errors.single),
        isFalse,
        reason: 'it was not inside a node',
      );
      // A check that fails on every frame reports the same error again.
      Plux.reportFlutterError(errors.single);
      final problem = problemsSince(before).single;
      expect(problem.code, PluxErrorCode.nodeBuildFailed);
      expect(problem.details['route'], 'text');
      expect(problem.details.containsKey('node'), isFalse);
      expect(problem.message, contains('route text'));
      expect(problem.message, contains('has no ScrollPosition attached'));
    },
  );

  testWidgets(
    'an error from app code names its type, never its message [DEV-020] '
    '(build log row 471)',
    (tester) async {
      await showText(tester);
      final errors = await _postFrameErrors(
        tester,
        () => const FormatException('card 4111 1111 1111 1111'),
      );
      final before = Plux.diagnostics.log.value.length;
      Plux.reportFlutterError(errors.single);
      final problem = problemsSince(before).single;
      expect(problem.message, contains('FormatException'));
      expect(problem.message, isNot(contains('4111')));
    },
  );

  testWidgets(
    'a layout error inside a node is reported once however often Flutter '
    'reports it [DEV-020] (build log row 471)',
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
      final before = Plux.diagnostics.log.value.length;
      expect(Plux.reportFlutterError(errors.first), isTrue);
      expect(Plux.reportFlutterError(errors.first), isTrue);
      expect(problemsSince(before), hasLength(1));
    },
  );
}
