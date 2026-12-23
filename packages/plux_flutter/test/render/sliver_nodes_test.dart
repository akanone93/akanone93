// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

// Every node in a sliver position yields a sliver (WGT-012, RT-020, build
// log row 432). On the phone dc-agenda became Flutter's red error screen,
// "A RenderViewport expected a child of type RenderSliver but received a
// child of type RenderErrorBox", and no PLX error was reported: a node in
// the CustomScrollView's slivers built a box. A box in a viewport fails as
// it is attached, the ErrorWidget that replaces it is a box too, and the
// error climbs until a box position shows it over the whole page. The
// runtime took SliverPersistentHeader for a box, so a test ID wrapped it in
// a box Semantics and a dev session in its box node marker; a hidden or
// failed node, and a component's fallback, built a box wherever it was.

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/plux_flutter.dart';
import 'package:plux_flutter/src/data/mocks.dart';

import '../support/compile.dart';
import '../support/harness.dart';

String _uuid(int n) =>
    '01c0c450-6c00-7000-8f52-${n.toRadixString(16).padLeft(12, '0')}';

Map<String, Object?> _text(int id, Object data) => {
  'id': _uuid(id),
  'type': 'Text',
  'props': {'data': data},
};

/// A component whose root is a sliver.
final Map<String, Object?> _talkCard = {
  'id': _uuid(40),
  'key': 'talk-card',
  'kind': 'component',
  'name': 'Talk card',
  'schemaVersion': '1.0.0',
  'version': 1,
  'root': {
    'id': _uuid(41),
    'type': 'SliverToBoxAdapter',
    'slots': {'child': _text(42, 'card')},
  },
};

/// A component whose sliver header fails to build: its height divides by
/// zero.
final Map<String, Object?> _brokenHeader = {
  'id': _uuid(50),
  'key': 'broken-header',
  'kind': 'component',
  'name': 'Broken header',
  'schemaVersion': '1.0.0',
  'version': 1,
  'props': [
    {'name': 'zero', 'type': 'double', 'required': true},
  ],
  'root': {
    'id': _uuid(51),
    'type': 'SliverPersistentHeader',
    'props': {
      'minExtent': {r'$expr': '48.0 / props.zero'},
      'maxExtent': 48.0,
    },
    'slots': {'child': _text(52, 'header')},
  },
};

/// dc-agenda's shape: a pinned app bar, a pinned header of filters with a
/// test ID, and a list of a data source with its status; then a sliver
/// that is hidden, and a component that is a sliver, with a test ID.
final Map<String, Object?> _agenda = {
  'id': _uuid(1),
  'key': 'agenda',
  'kind': 'page',
  'pageKind': 'screen',
  'route': 'agenda',
  'schemaVersion': '1.0.0',
  'title': 'agenda',
  'dataSources': [
    {
      'id': _uuid(2),
      'name': 'talks',
      'kind': 'static',
      'type': 'list<string>',
      'config': {
        'value': ['keynote'],
      },
      'mock': ['keynote'],
    },
  ],
  'root': {
    'id': _uuid(10),
    'type': 'Scaffold',
    'slots': {
      'body': {
        'id': _uuid(11),
        'type': 'CustomScrollView',
        'slots': {
          'slivers': [
            {
              'id': _uuid(12),
              'type': 'SliverAppBar',
              'props': {'pinned': true},
              'slots': {'title': _text(13, 'agenda')},
            },
            {
              'id': _uuid(14),
              'type': 'SliverPersistentHeader',
              'testId': 'filters',
              'props': {'pinned': true, 'minExtent': 48.0, 'maxExtent': 48.0},
              'slots': {'child': _text(15, 'filters')},
            },
            {
              'id': _uuid(16),
              'type': 'SliverList',
              'props': {
                'items': {r'$expr': 'data.talks.value ?? []'},
                'status': {r'$expr': 'data.talks.status'},
              },
              'slots': {
                'item': _text(17, {r'$expr': 'item'}),
                'empty': _text(18, 'no talks'),
                'loading': _text(19, 'loading talks'),
                'error': _text(20, 'talks failed'),
              },
            },
            {
              'id': _uuid(21),
              'type': 'SliverToBoxAdapter',
              'visible': false,
              'slots': {'child': _text(22, 'hidden')},
            },
            {
              'id': _uuid(23),
              'testId': 'card',
              'component': {'id': _uuid(40), 'version': 1},
            },
          ],
        },
      },
    },
  },
};

/// A page whose header's height binding fails when it is evaluated (a
/// division by zero is not finite), so the header's node fails to build.
final Map<String, Object?> _broken = {
  'id': _uuid(30),
  'key': 'broken',
  'kind': 'page',
  'pageKind': 'screen',
  'route': 'broken',
  'schemaVersion': '1.0.0',
  'title': 'broken',
  'state': [
    {'id': _uuid(31), 'name': 'zero', 'type': 'double', 'default': 0.0},
  ],
  'root': {
    'id': _uuid(32),
    'type': 'CustomScrollView',
    'slots': {
      'slivers': [
        {
          'id': _uuid(33),
          'type': 'SliverPersistentHeader',
          'props': {
            'minExtent': {r'$expr': '48.0 / page.zero'},
            'maxExtent': 48.0,
          },
          'slots': {'child': _text(34, 'header')},
        },
        {
          'id': _uuid(35),
          'type': 'SliverToBoxAdapter',
          'slots': {'child': _text(36, 'below')},
        },
      ],
    },
  },
};

/// A page whose sliver component fails: the component shows its fallback,
/// and the page the rest.
final Map<String, Object?> _brokenPart = {
  'id': _uuid(60),
  'key': 'broken-part',
  'kind': 'page',
  'pageKind': 'screen',
  'route': 'broken-part',
  'schemaVersion': '1.0.0',
  'title': 'broken part',
  'root': {
    'id': _uuid(61),
    'type': 'CustomScrollView',
    'slots': {
      'slivers': [
        {
          'id': _uuid(62),
          'component': {'id': _uuid(50), 'version': 1},
          'props': {'zero': 0.0},
        },
        {
          'id': _uuid(63),
          'type': 'SliverToBoxAdapter',
          'slots': {'child': _text(64, 'after')},
        },
      ],
    },
  },
};

void main() {
  late Harness h;
  setUp(() async => h = await Harness.create());
  tearDown(() => h.close());

  Future<void> start(WidgetTester tester) async {
    final bundles = await tester.runAsync(
      () => compileDocuments('widgets', (dir) {
        addPage(dir, 'gallery', _agenda);
        addPage(dir, 'gallery', _broken);
        addPage(dir, 'gallery', _brokenPart);
        addComponent(dir, 'gallery', _talkCard);
        addComponent(dir, 'gallery', _brokenHeader);
      }),
    );
    await tester.runAsync(
      () => h.startFrom(bundles!['']!, {'gallery': bundles['gallery']!}),
    );
  }

  Future<void> show(WidgetTester tester, Widget view) async {
    await tester.pumpWidget(MaterialApp(home: PluxScope(child: view)));
    await settle(tester);
  }

  Iterable<PluxErrorCode> codes() =>
      h.errors.map((e) => e.code).where((c) => c != PluxErrorCode.syncFailed);

  testWidgets(
    "a sliver list's loading, error and empty slots, a header with a test ID and a hidden sliver keep the viewport [WGT-012] [RT-020] (build log row 432)",
    (tester) async {
      await start(tester);
      // A built bundle carries no success mock: the source's own value is
      // the success.
      for (final (mock, shown) in [
        (DataMockState.loading, 'loading talks'),
        (DataMockState.error, 'talks failed'),
        (DataMockState.empty, 'no talks'),
        (null, 'keynote'),
      ]) {
        h.runtime.dataMocks.replaceAll({'talks': ?mock});
        await show(tester, PluxView('agenda', key: UniqueKey()));
        expect(tester.takeException(), isNull, reason: shown);
        expect(find.text(shown), findsOneWidget);
        expect(find.text('filters'), findsOneWidget);
        expect(find.text('hidden'), findsNothing);
        expect(find.text('card'), findsOneWidget);
      }
      // The error mock's failure is reported, as a real one is; nothing else.
      expect(codes().toSet(), {PluxErrorCode.dataHttpError});
    },
  );

  testWidgets(
    'in a dev session the node markers leave a sliver header a sliver [DEV-020] [WGT-012] (build log row 432)',
    (tester) async {
      await start(tester);
      h.runtime.dataMocks.replaceAll({'talks': DataMockState.loading});
      final host = DevNodeHost();
      addTearDown(host.dispose);
      await show(
        tester,
        DevNodeScope(host: host, child: const PluxView('agenda')),
      );
      expect(tester.takeException(), isNull);
      expect(find.text('filters'), findsOneWidget);
      expect(find.text('loading talks'), findsOneWidget);
      expect(find.text('card'), findsOneWidget);
      expect(codes(), isEmpty);
    },
  );

  testWidgets(
    'a sliver whose node fails is reported, and builds a sliver while the page shows its fallback [RT-020] [WGT-012] (build log row 432)',
    (tester) async {
      await start(tester);
      await show(tester, const PluxView('broken'));
      expect(tester.takeException(), isNull);
      expect(codes(), contains(PluxErrorCode.nodeBuildFailed));
      expect(find.text('fallback PLX-4001'), findsOneWidget);
    },
  );

  testWidgets(
    'a sliver component whose node fails is reported, and shows its fallback as a sliver [RT-020] [WGT-012] (build log row 432)',
    (tester) async {
      await start(tester);
      await show(tester, const PluxView('broken-part'));
      expect(tester.takeException(), isNull);
      expect(codes(), contains(PluxErrorCode.nodeBuildFailed));
      expect(find.text('fallback PLX-4001'), findsOneWidget);
      expect(find.text('after'), findsOneWidget);
    },
  );
}
