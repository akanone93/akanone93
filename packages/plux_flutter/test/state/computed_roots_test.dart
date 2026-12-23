// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

// Computed state reads the roots every other expression of its scope reads
// (STA-004, build log row 436). The pages pass and ps-receipt computed
// `reg` as `first(data.reg.value ?? [])` over a page source, which the
// compiler accepts, and the runtime reported PLX-4002 "computed state reg:
// pxl: invalidInput: no value for root "data"": a page's and a component's
// computed entries had no `data` and no `device` root.

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/plux_flutter.dart';
import 'package:plux_flutter/src/data/mocks.dart';

import '../support/compile.dart';
import '../support/harness.dart';

String _uuid(int n) =>
    '01c0c450-6c00-7000-8f53-${n.toRadixString(16).padLeft(12, '0')}';

Map<String, Object?> _text(int id, Object data) => {
  'id': _uuid(id),
  'type': 'Text',
  'props': {'data': data},
};

/// A plugin source the component reads: its scope has the plugin's and the
/// app's sources, its page's are the page's own.
final Map<String, Object?> _picks = {
  'id': _uuid(1),
  'name': 'picks',
  'kind': 'static',
  'type': 'list<string>',
  'config': {
    'value': ['one'],
  },
  'mock': ['one'],
};

/// A component whose computed entries read a source and the device.
final Map<String, Object?> _pick = {
  'id': _uuid(2),
  'key': 'pick',
  'kind': 'component',
  'name': 'Pick',
  'schemaVersion': '1.0.0',
  'version': 1,
  'state': [
    {
      'id': _uuid(3),
      'name': 'pick',
      'type': 'string?',
      'computed': {r'$expr': 'first(data.picks.value ?? [])'},
    },
    {
      'id': _uuid(4),
      'name': 'size',
      'type': 'string',
      'computed': {r'$expr': 'device.darkMode ? "dark" : "light"'},
    },
  ],
  'root': _text(5, {
    r'$expr': '"pick " + (component.pick ?? "-") + " " + component.size',
  }),
};

/// pass's shape: page state computed over a page source, and over the
/// device.
final Map<String, Object?> _page = {
  'id': _uuid(10),
  'key': 'computed',
  'kind': 'page',
  'pageKind': 'screen',
  'route': 'computed',
  'schemaVersion': '1.0.0',
  'title': 'computed',
  'dataSources': [
    {
      'id': _uuid(11),
      'name': 'reg',
      'kind': 'static',
      'type': 'list<string>',
      'config': {
        'value': ['first'],
      },
      'mock': ['first'],
    },
  ],
  'state': [
    {
      'id': _uuid(12),
      'name': 'reg',
      'type': 'string?',
      'computed': {r'$expr': 'first(data.reg.value ?? [])'},
    },
    {
      'id': _uuid(13),
      'name': 'size',
      'type': 'string',
      'computed': {r'$expr': 'device.darkMode ? "dark" : "light"'},
    },
  ],
  'root': {
    'id': _uuid(14),
    'type': 'Scaffold',
    'slots': {
      'body': {
        'id': _uuid(15),
        'type': 'Column',
        'children': [
          _text(16, {r'$expr': '"reg " + (page.reg ?? "-") + " " + page.size'}),
          {
            'id': _uuid(17),
            'component': {'id': _uuid(2), 'version': 1},
          },
        ],
      },
    },
  },
};

void main() {
  late Harness h;
  setUp(() async => h = await Harness.create());
  tearDown(() => h.close());

  testWidgets(
    "a page's and a component's computed state read data and device, and follow a source's change [STA-004] [DAT-001] (build log row 436)",
    (tester) async {
      tester.view
        ..physicalSize = const Size(800, 1200)
        ..devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      final bundles = await tester.runAsync(
        () => compileDocuments('widgets', (dir) {
          addPage(dir, 'gallery', _page);
          addComponent(dir, 'gallery', _pick);
          editJson('$dir/plugins/gallery/plugin.json', (d) {
            d['dataSources'] = [...d['dataSources']! as List<Object?>, _picks];
          });
        }),
      );
      await tester.runAsync(
        () => h.startFrom(bundles!['']!, {'gallery': bundles['gallery']!}),
      );
      await tester.pumpWidget(
        const MaterialApp(home: PluxScope(child: PluxView('computed'))),
      );
      await settle(tester);
      Iterable<PluxException> problems() =>
          h.errors.where((e) => e.code != PluxErrorCode.syncFailed);

      expect(problems(), isEmpty);
      expect(find.text('reg first light'), findsOneWidget);
      expect(find.text('pick one light'), findsOneWidget);

      // The sources change, empty and back: the entries reading them
      // follow.
      h.runtime.dataMocks.replaceAll({
        'reg': DataMockState.empty,
        'picks': DataMockState.empty,
      });
      await settle(tester);
      expect(find.text('reg - light'), findsOneWidget);
      expect(find.text('pick - light'), findsOneWidget);
      h.runtime.dataMocks.replaceAll({});
      await settle(tester);
      expect(find.text('reg first light'), findsOneWidget);
      expect(find.text('pick one light'), findsOneWidget);

      // The device changes: so do the entries reading it.
      Plux.setThemeMode(ThemeMode.dark);
      await settle(tester);
      expect(find.text('reg first dark'), findsOneWidget);
      expect(find.text('pick one dark'), findsOneWidget);
      expect(tester.takeException(), isNull);
      expect(problems(), isEmpty);
    },
  );

  testWidgets(
    "the app's and a plugin's computed state read data and device, and follow a source's change [STA-004] [DAT-001] (Appendix E.2)",
    (tester) async {
      tester.view
        ..physicalSize = const Size(800, 1200)
        ..devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      final bundles = await tester.runAsync(
        () => compileDocuments('widgets', (dir) {
          addPage(dir, 'gallery', {
            ..._page,
            'state': <Object?>[],
            'dataSources': <Object?>[],
            'root': _text(30, {
              r'$expr': '"app " + (app.top ?? "-") + " " + app.mode + " plugin " + (plugin.pick ?? "-") + " " + plugin.mode',
            }),
          });
          editJson('$dir/plugins/gallery/plugin.json', (d) {
            d['dataSources'] = [...d['dataSources']! as List<Object?>, _picks];
            d['state'] = [
              ...(d['state'] as List<Object?>? ?? const []),
              {
                'id': _uuid(31),
                'name': 'pick',
                'type': 'string?',
                'computed': {r'$expr': 'first(data.picks.value ?? [])'},
              },
              {
                'id': _uuid(32),
                'name': 'mode',
                'type': 'string',
                'computed': {r'$expr': 'device.darkMode ? "dark" : "light"'},
              },
            ];
          });
          editJson('$dir/app.json', (d) {
            d['dataSources'] = [
              ...(d['dataSources'] as List<Object?>? ?? const []),
              {
                'id': _uuid(33),
                'name': 'tops',
                'kind': 'static',
                'type': 'list<string>',
                'config': {
                  'value': ['top'],
                },
                'mock': ['top'],
              },
            ];
            d['state'] = [
              ...(d['state'] as List<Object?>? ?? const []),
              {
                'id': _uuid(34),
                'name': 'top',
                'type': 'string?',
                'computed': {r'$expr': 'first(data.tops.value ?? [])'},
              },
              {
                'id': _uuid(35),
                'name': 'mode',
                'type': 'string',
                'computed': {r'$expr': 'device.darkMode ? "dark" : "light"'},
              },
            ];
          });
        }),
      );
      await tester.runAsync(
        () => h.startFrom(bundles!['']!, {'gallery': bundles['gallery']!}),
      );
      await tester.pumpWidget(
        const MaterialApp(home: PluxScope(child: PluxView('computed'))),
      );
      await settle(tester);
      Iterable<PluxException> problems() =>
          h.errors.where((e) => e.code != PluxErrorCode.syncFailed);

      expect(problems(), isEmpty);
      expect(find.text('app top light plugin one light'), findsOneWidget);

      h.runtime.dataMocks.replaceAll({
        'tops': DataMockState.empty,
        'picks': DataMockState.empty,
      });
      await settle(tester);
      expect(find.text('app - light plugin - light'), findsOneWidget);
      h.runtime.dataMocks.replaceAll({});
      await settle(tester);
      expect(find.text('app top light plugin one light'), findsOneWidget);

      Plux.setThemeMode(ThemeMode.dark);
      await settle(tester);
      expect(find.text('app top dark plugin one dark'), findsOneWidget);
      expect(tester.takeException(), isNull);
      expect(problems(), isEmpty);
    },
  );

  testWidgets(
    "the app's and a plugin's device root follows the platform, with nothing else changing [STA-004] (Appendix E.2)",
    (tester) async {
      tester.view
        ..physicalSize = const Size(400, 800)
        ..devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      addTearDown(tester.platformDispatcher.clearAllTestValues);
      Map<String, Object?> entry(int id, String name, String expr) => {
        'id': _uuid(id),
        'name': name,
        'type': 'string',
        'computed': {r'$expr': expr},
      };
      const dark = 'device.darkMode ? "dark" : "light"';
      const size = 'device.sizeClass == "expanded" ? "wide" : "narrow"';
      const scale = 'device.textScale > 1.2 ? "big" : "small"';
      final bundles = await tester.runAsync(
        () => compileDocuments('widgets', (dir) {
          addPage(dir, 'gallery', {
            ..._page,
            'state': <Object?>[],
            'dataSources': <Object?>[],
            'root': _text(40, {
              r'$expr': 'app.dark + " " + app.size + " " + app.scale + " | " + plugin.dark + " " + plugin.size + " " + plugin.scale',
            }),
          });
          editJson('$dir/plugins/gallery/plugin.json', (d) {
            d['state'] = [
              ...(d['state'] as List<Object?>? ?? const []),
              entry(41, 'dark', dark),
              entry(42, 'size', size),
              entry(43, 'scale', scale),
            ];
          });
          editJson('$dir/app.json', (d) {
            d['state'] = [
              ...(d['state'] as List<Object?>? ?? const []),
              entry(44, 'dark', dark),
              entry(45, 'size', size),
              entry(46, 'scale', scale),
            ];
          });
        }),
      );
      await tester.runAsync(
        () => h.startFrom(bundles!['']!, {'gallery': bundles['gallery']!}),
      );
      await tester.pumpWidget(
        const MaterialApp(home: PluxScope(child: PluxView('computed'))),
      );
      await settle(tester);
      expect(
        find.text('light narrow small | light narrow small'),
        findsOneWidget,
      );

      tester.platformDispatcher.platformBrightnessTestValue = Brightness.dark;
      await settle(tester);
      expect(
        find.text('dark narrow small | dark narrow small'),
        findsOneWidget,
      );

      tester.view.physicalSize = const Size(1000, 800);
      await settle(tester);
      expect(find.text('dark wide small | dark wide small'), findsOneWidget);

      tester.platformDispatcher.textScaleFactorTestValue = 1.5;
      await settle(tester);
      expect(find.text('dark wide big | dark wide big'), findsOneWidget);
      expect(
        h.errors.where((e) => e.code != PluxErrorCode.syncFailed),
        isEmpty,
      );
    },
  );
}
