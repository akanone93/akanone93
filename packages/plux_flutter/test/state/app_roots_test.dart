// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'dart:typed_data';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/plux_flutter.dart';
import 'package:plux_flutter/src/bundle/container.dart';
import 'package:plux_flutter/src/bundle/fbs/bundle_fbs_generated.dart' as fbs;
import 'package:plux_flutter/src/core/app_state.dart';
import 'package:plux_flutter/src/pxl/types.dart';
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

/// The roots the app scope's computed entries read besides `app` (STA-004,
/// row 361): `user`, `flags` and `experiment`, as everywhere else, on the
/// features project, whose app declares the user attribute `email` and the
/// flag `greeting` (default "Hello"); its tasks plugin reads both.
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
}
