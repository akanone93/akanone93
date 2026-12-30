// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// The device's run of the action conformance vectors (CHN-009), described
/// in `schema/testdata/actions/README.md`. The server's runner reads the
/// same files and bundles.
library;

import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/plux_flutter.dart';
import 'package:plux_flutter/src/actions/action_error.dart';
import 'package:plux_flutter/src/actions/handlers.dart';
import 'package:plux_flutter/src/core/app_state.dart';

import '../support/harness.dart';

/// The members of [value], an object that has no other than [known].
Map<String, Object?> _object(Object? value, Set<String> known) {
  final map = value! as Map<String, Object?>;
  final unknown = map.keys.toSet().difference(known);
  if (unknown.isNotEmpty) throw StateError('unknown members $unknown');
  return map;
}

List<Object?> _list(Object? value) => (value as List<Object?>?) ?? const [];

/// The page keys of a file, from its documents.
List<String> _pages(Map<String, Object?> project) => [
  for (final path in project.keys)
    if (path.endsWith('.page.json'))
      (project[path]! as Map<String, Object?>)['key']! as String,
];

/// The scripted answers that are left, by step ID.
final class _Script {
  _Script(Object? script) {
    for (final e in ((script as Map<String, Object?>?) ?? const {}).entries) {
      _left[e.key] = [
        for (final a in _list(e.value))
          _object(a, {'output', 'error', 'delayMs'}),
      ];
    }
  }

  final Map<String, List<Map<String, Object?>>> _left = {};

  /// Calls the script did not answer.
  final List<String> unscripted = [];

  List<String> get unused => [
    for (final e in _left.entries)
      if (e.value.isNotEmpty) e.key,
  ];

  ActionHandler get handler => FunctionHandler((_, inputs) {
    final step = inputs['key']! as String;
    final answers = _left[step];
    if (answers == null || answers.isEmpty) {
      unscripted.add(step);
      throw const ActionError.validation('unscripted');
    }
    final answer = answers.removeAt(0);
    StepResult result() {
      if (answer['error'] case final Object e) {
        final error = _object(e, {'kind', 'code'});
        throw ActionError(
          ActionErrorKind.values.byName(error['kind']! as String),
          PluxErrorCode.values.firstWhere((c) => c.id == error['code']),
          'scripted',
        );
      }
      return StepDone(answer['output']);
    }

    final delay = answer['delayMs'] as int? ?? 0;
    if (delay == 0) return result();
    return Future<StepResult>.delayed(Duration(milliseconds: delay), result);
  });
}

/// Lets [time] pass for the engine's clock and the test's.
Future<void> _pass(WidgetTester tester, Harness h, Duration time) async {
  const tick = Duration(milliseconds: 250);
  for (var left = time; left > Duration.zero; left -= tick) {
    final d = left < tick ? left : tick;
    h.runtime.devClock.advance(d);
    await tester.pump(d);
  }
}

Future<void> _run(
  WidgetTester tester,
  Harness h,
  Map<String, Object?> file,
  Map<String, Object?> vector,
) async {
  tester.view.physicalSize = const Size(1000, 8000);
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);

  final script = _Script(vector['script']);
  final original = builtInHandlers['kvGet']!;
  builtInHandlers['kvGet'] = script.handler;
  addTearDown(() => builtInHandlers['kvGet'] = original);

  final bundle = _object(file['bundle'], {'app', 'plugins'});
  Uint8List bytes(Object? b) =>
      base64Decode(_object(b, {'key', 'hash', 'data'})['data']! as String);
  await tester.runAsync(
    () => h.startFrom(bytes(bundle['app']), {
      for (final p in _list(bundle['plugins']))
        (p! as Map<String, Object?>)['key']! as String: bytes(p),
    }),
  );
  h.runtime.devClock.set(const Duration(hours: 1));

  final start = _object(vector['start'], {'page', 'params'});
  await tester.pumpWidget(
    MaterialApp(
      home: PluxScope(
        child: Scaffold(
          body: PluxView(
            start['page']! as String,
            inputs: (start['params'] as Map<String, Object?>?) ?? const {},
          ),
        ),
      ),
    ),
  );
  await settle(tester);

  for (final value in _list(vector['events'])) {
    final event = _object(value, {'fire', 'back', 'afterMs'});
    await _pass(
      tester,
      h,
      Duration(milliseconds: event['afterMs'] as int? ?? 0),
    );
    if (event['back'] == true) {
      await tester.binding.handlePopRoute();
    } else {
      await tester.tap(find.text(event['fire']! as String));
    }
    await tester.pump();
    // Long enough for a page transition.
    await tester.pump(const Duration(seconds: 1));
    // Only a scripted answer or its retry takes longer than a debounce does;
    // the server takes no time either.
    await _pass(
      tester,
      h,
      vector['script'] == null
          ? const Duration(milliseconds: 400)
          : const Duration(seconds: 90),
    );
  }
  await settle(tester);

  expect(script.unscripted, isEmpty, reason: 'calls without an answer');
  expect(script.unused, isEmpty, reason: 'answers nothing used');

  final expected = _object(vector['expect'], {
    'trace',
    'state',
    'navigation',
    'errors',
    'problems',
  });
  final runs = h.runtime.traces.runs;
  expect(
    [
      for (final run in runs)
        for (final s in run.steps)
          {
            'step': s.id,
            'attempt': s.attempts,
            'outcome': s.status.name,
            if (s.inputs.values.contains(PluxStepTrace.redacted))
              'redacted': [
                for (final e in s.inputs.entries)
                  if (e.value == PluxStepTrace.redacted) e.key,
              ]..sort(),
          },
    ],
    expected['trace'],
    reason: 'trace',
  );
  final container = Plux.container;
  for (final scope in (expected['state']! as Map<String, Object?>).entries) {
    final values = switch (scope.key) {
      'app' => container.read(appStateProvider),
      'plugin' => container.read(pluginStateProvider('notes')),
      _ => fail('no scope ${scope.key}'),
    };
    expect(
      {
        for (final name in (scope.value! as Map<String, Object?>).keys)
          name: values[name],
      },
      scope.value,
      reason: scope.key,
    );
  }
  final texts = [
    for (final t in tester.widgetList<Text>(
      find.byType(Text, skipOffstage: false),
    ))
      t.data,
  ];
  final pages = _pages(file['project']! as Map<String, Object?>);
  expect(
    [
      for (final t in texts)
        for (final p in pages)
          if (t == 'page $p') p,
    ],
    expected['navigation'],
    reason: 'navigation',
  );
  expect(
    [
      for (final run in runs)
        if (run.status == PluxTraceStatus.failed)
          {'kind': run.errorKind, 'code': run.errorCode},
    ],
    _list(expected['errors']),
    reason: 'errors',
  );
  expect(
    [
      for (final e in h.errors)
        // The harness starts offline, so the startup sync fails.
        if (e.code != PluxErrorCode.syncFailed) e.code.id,
    ],
    _list(expected['problems']),
    reason: 'problems',
  );

  await tester.pumpWidget(const SizedBox());
  h.runtime.devClock.reset();
}

void main() {
  final files =
      Directory('../../schema/testdata/actions')
          .listSync()
          .whereType<File>()
          .where((f) => f.path.endsWith('.json'))
          .toList()
        ..sort((a, b) => a.path.compareTo(b.path));

  test('there are vectors [CHN-009]', () => expect(files, isNotEmpty));

  for (final f in files) {
    final name = f.uri.pathSegments.last;
    final file = _object(jsonDecode(f.readAsStringSync()), {
      'project',
      'bundle',
      'vectors',
    });
    group(name, () {
      late Harness h;
      setUp(() async => h = await Harness.create());
      tearDown(() => h.close());

      for (final v in _list(file['vectors'])) {
        final vector = _object(v, {
          'id',
          'requirement',
          'channel',
          'engine',
          'start',
          'script',
          'events',
          'expect',
        });
        // A text channel's behaviour is not the device's, and `engine` marks
        // what this runner cannot drive.
        if (vector['channel'] == 'text' || vector['engine'] == 'server') {
          continue;
        }
        testWidgets(
          '${vector['id']} runs as the vector says [CHN-009]',
          (tester) => _run(tester, h, file, vector),
        );
      }
    });
  }
}
