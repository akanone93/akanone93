// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/plux_flutter.dart';
import 'package:plux_flutter/src/bundle/container.dart';
import 'package:plux_flutter/src/bundle/fbs/bundle_fbs_generated.dart' as fbs;
import 'package:plux_flutter/src/core/app_state.dart';
import 'package:plux_flutter/src/pxl/types.dart';
import 'package:plux_flutter/src/render/scope.dart';
import 'package:plux_flutter/src/state/scope_state.dart';

import '../support/harness.dart';

/// A scope with the app scope's roots and evaluator and its own entries.
final class _Scope extends Notifier<Map<String, Object?>> with ScopeValues {
  _Scope(this.m);
  final ScopeModel m;

  @override
  ScopeModel? get model => m;

  @override
  Map<String, Object?> build() => initialValues();
}

/// The program of [bundle] that reads [path], nothing else, as a string.
Program _reading(Uint8List bundle, String path) {
  final b = BundleContainer.parse(bundle);
  for (final s in b.ofKind(SectionKind.pxl)) {
    for (final p in fbs.Programs(s.data).programs ?? const <fbs.Program>[]) {
      final program = Program.decode(Uint8List.fromList(p.code!));
      if (const {'string', 'string?'}.contains(program.result) &&
          program.reads.length == 1 &&
          program.reads.single == path) {
        return program;
      }
    }
  }
  throw StateError('no program reads only $path');
}

/// A computed `string?` entry [name] that runs [program].
StateDecl _computed(String name, Program program) => StateDecl(
  name: name,
  id: '',
  typeExpr: 'string?',
  type: PxlType.parse('string?', (_) => null),
  defaultValue: null,
  computed: program,
);

/// A scope of [kind] with [of]'s roots and evaluator and [decls].
NotifierProvider<_Scope, Map<String, Object?>> _like(
  ScopeModel of,
  StateScopeKind kind,
  List<StateDecl> decls,
) => NotifierProvider<_Scope, Map<String, Object?>>(
  () => _Scope(
    ScopeModel(
      kind: kind,
      owner: of.owner,
      decls: decls,
      evaluate: of.evaluate,
      types: of.types,
      report: of.report,
      parents: of.parents,
      extraRoots: of.extraRoots,
    ),
  ),
  dependencies: [appStateProvider, pluginStateProvider, appUserRootProvider],
);

/// Checks that a scope of [kind] with [of]'s roots gives its computed
/// entries `user` and `flags` (row 361): reading `user.email` and
/// `flags.greeting` from the tasks plugin's programs, the first follows the
/// host user context; a user change that leaves what an entry reads alone
/// evaluates nothing again and notifies nobody.
void _readsUserAndFlags(
  Harness h,
  Uint8List tasks,
  ScopeModel of,
  StateScopeKind kind,
) {
  final provider = _like(of, kind, [
    _computed('mail', _reading(tasks, 'user.email')),
    _computed('greeting', _reading(tasks, 'flags.greeting')),
  ]);
  final changes = <Map<String, Object?>>[];
  final sub = Plux.container.listen(provider, (_, next) => changes.add(next));
  addTearDown(sub.close);

  expect(Plux.container.read(provider), {
    'mail': 'one@example.com',
    'greeting': 'Hello',
  });
  expect(
    of.extraRoots?.call(),
    containsPair('experiment', isA<Map<String, Object?>>()),
  );
  expect(h.errors, isEmpty);

  final scope = Plux.container.read(provider.notifier);
  final evaluated = scope.computations;
  Plux.setUserContext(
    const PluxUser(id: 'u2', attributes: {'email': 'one@example.com'}),
  );
  expect(Plux.container.read(provider)['mail'], 'one@example.com');
  expect(scope.computations, evaluated);
  expect(changes, isEmpty);

  Plux.setUserContext(
    const PluxUser(id: 'u2', attributes: {'email': 'two@example.com'}),
  );
  expect(Plux.container.read(provider), {
    'mail': 'two@example.com',
    'greeting': 'Hello',
  });
  expect(changes, hasLength(1));
  expect(h.errors, isEmpty);
}

/// The roots the app scope's computed entries read besides `app` (STA-004,
/// row 361): `user`, `flags` and `experiment`, as everywhere else, on the
/// features project, whose app declares the user attribute `email` and the
/// flag `greeting` (default "Hello"); its tasks plugin reads both. The
/// plugin, page and component scopes' computed entries read them too.
void main() {
  final g = Harness.goldens;
  late Harness h;

  setUp(() async => h = await Harness.create());
  tearDown(() => h.close());

  testWidgets(
    'an app computed entry reads user, flags and experiment and follows the host user context [STA-004] [HST-011]',
    (tester) async {
      final tasks = g.bundles['features/tasks.pxb']!;
      await tester.runAsync(
        () =>
            h.startFrom(g.bundles['features/features.pxb']!, {'tasks': tasks}),
      );
      Plux.setUserContext(
        const PluxUser(id: 'u1', attributes: {'email': 'one@example.com'}),
      );
      final app = Plux.container.read(appStateProvider.notifier).model!;
      StateDecl computed(String name, String path) => StateDecl(
        name: name,
        id: '',
        typeExpr: 'string?',
        type: PxlType.parse('string?', (_) => null),
        defaultValue: null,
        computed: _reading(tasks, path),
      );
      final provider = NotifierProvider<_Scope, Map<String, Object?>>(
        () => _Scope(
          ScopeModel(
            kind: StateScopeKind.app,
            owner: '',
            decls: [
              computed('mail', 'user.email'),
              computed('greeting', 'flags.greeting'),
            ],
            evaluate: app.evaluate,
            types: app.types,
            report: app.report,
            parents: app.parents,
            extraRoots: app.extraRoots,
          ),
        ),
        dependencies: [appUserRootProvider],
      );
      final sub = Plux.container.listen(provider, (_, _) {});
      addTearDown(sub.close);

      expect(Plux.container.read(provider), {
        'mail': 'one@example.com',
        'greeting': 'Hello',
      });
      expect(
        app.extraRoots?.call(),
        containsPair('experiment', isA<Map<String, Object?>>()),
      );
      expect(h.errors, isEmpty);

      Plux.setUserContext(
        const PluxUser(id: 'u1', attributes: {'email': 'two@example.com'}),
      );
      expect(Plux.container.read(provider)['mail'], 'two@example.com');
      await tester.pump(Duration.zero);
      expect(h.errors, isEmpty);
    },
  );

  // A step and a binding reading env failed with "no value for root env":
  // the bundle carried no values and no scope gave the root (build log
  // row 364). Environment variables are compiled into bundles (ADR-0061),
  // every environment's value (REL-004); the runtime reads its own.
  testWidgets(
    'env holds the variables of the configured environment, in every scope [GOV-010] [DAT-003] (build log row 364)',
    (tester) async {
      await tester.runAsync(
        () => h.startFrom(g.bundles['features/features.pxb']!, {
          'tasks': g.bundles['features/tasks.pxb']!,
        }),
      );
      final app = Plux.container.read(appStateProvider.notifier).model!;
      expect(app.extraRoots?.call()['env'], {
        'apiBaseUrl': 'https://api.example.com',
      });
      final plugin = Plux.container
          .read(pluginStateProvider('tasks').notifier)
          .model!;
      expect(plugin.extraRoots?.call()['env'], {
        'apiBaseUrl': 'https://api.example.com',
      });
    },
  );

  testWidgets(
    'a plugin computed entry reads user, flags and experiment and follows the host user context [STA-004] [HST-011]',
    (tester) async {
      final tasks = g.bundles['features/tasks.pxb']!;
      await tester.runAsync(
        () =>
            h.startFrom(g.bundles['features/features.pxb']!, {'tasks': tasks}),
      );
      Plux.setUserContext(
        const PluxUser(id: 'u1', attributes: {'email': 'one@example.com'}),
      );
      final plugin = Plux.container
          .read(pluginStateProvider('tasks').notifier)
          .model!;
      _readsUserAndFlags(h, tasks, plugin, StateScopeKind.plugin);
      await tester.pump(Duration.zero);
      expect(h.errors, isEmpty);
    },
  );

  testWidgets(
    'a page computed entry reads user, flags and experiment and follows the host user context [STA-004] [HST-011]',
    (tester) async {
      final tasks = g.bundles['features/tasks.pxb']!;
      await tester.runAsync(
        () =>
            h.startFrom(g.bundles['features/features.pxb']!, {'tasks': tasks}),
      );
      Plux.setUserContext(
        const PluxUser(id: 'u1', attributes: {'email': 'one@example.com'}),
      );
      await tester.pumpWidget(
        const MaterialApp(home: PluxScope(child: PluxView('tasks'))),
      );
      await settle(tester);
      final page = tester
          .widgetList<RenderScopeWidget>(find.byType(RenderScopeWidget))
          .first
          .scope
          .state!
          .model!;
      expect(page.kind, StateScopeKind.page);
      // The fixture page's own problems (its native slot and data source,
      // which the harness does not provide) are not the probe's.
      h.errors.clear();
      _readsUserAndFlags(h, tasks, page, StateScopeKind.page);
      await tester.pump(Duration.zero);
    },
  );

  testWidgets(
    'a component computed entry reads user, flags and experiment and follows the host user context [STA-004] [HST-011]',
    (tester) async {
      final tasks = g.bundles['features/tasks.pxb']!;
      await tester.runAsync(
        () =>
            h.startFrom(g.bundles['features/features.pxb']!, {'tasks': tasks}),
      );
      Plux.setUserContext(
        const PluxUser(id: 'u1', attributes: {'email': 'one@example.com'}),
      );
      await tester.pumpWidget(
        const MaterialApp(home: PluxScope(child: PluxView('tasks'))),
      );
      await settle(tester);
      // The list page shows the app's badge component whatever its data.
      final component = tester
          .widgetList<RenderScopeWidget>(find.byType(RenderScopeWidget))
          .map((w) => w.scope.componentState?.model)
          .firstWhere((m) => m?.kind == StateScopeKind.component)!;
      h.errors.clear();
      _readsUserAndFlags(h, tasks, component, StateScopeKind.component);
      await tester.pump(Duration.zero);
    },
  );
}
