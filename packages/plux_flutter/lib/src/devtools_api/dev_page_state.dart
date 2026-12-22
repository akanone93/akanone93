// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// What the pages on screen keep when a dev bundle is hot-applied
/// (`DEV-010`, ADR-0089).
///
/// Every release builds its pages anew, and so does every dev bundle, which
/// is a release of its own: what a page held in memory would be lost with
/// each edit. In a dev session a page that goes leaves its values here, and
/// the page built in its place from the dev bundle starts with those that
/// still mean the same. Stored values (`session`, `persisted`, `secure`)
/// are not kept here: they are read, migrated or started again from the
/// store as in any release (`STA-040`).
library;

import 'package:plux_flutter/src/bundle/container.dart';
import 'package:plux_flutter/src/bundle/fbs/bundle_fbs_generated.dart' as fbs;
import 'package:plux_flutter/src/core/active_release.dart';
import 'package:plux_flutter/src/errors/plux_exception.dart';
import 'package:plux_flutter/src/render/sections.dart';
import 'package:plux_flutter/src/state/persistence.dart' show Persistence;
import 'package:plux_flutter/src/state/scope_state.dart';

/// What a page left in its view.
typedef _Left = ({
  ActiveRelease release,
  String page,
  Map<String, StateDecl> decls,
  Map<String, Object?> values,
});

/// The state the pages on screen hand on from one dev bundle to the next.
final class DevPageState {
  final Expando<_Left> _left = Expando();
  final Set<(String page, String scope)> _reset = {};
  ActiveRelease? _applied;

  /// Whether a dev session has applied a bundle and is not over.
  bool get live => _applied != null;

  /// A dev bundle was hot-applied as [release]: its pages take over what
  /// the pages before them held. Null when the session is over: every
  /// release after it starts its pages afresh.
  void applied(ActiveRelease? release) {
    _applied = release;
    _reset.clear();
  }

  /// The [scopes] of page [page], as the compiler names them
  /// (`page.<entry>`), start from their defaults in the release just
  /// applied.
  void reset(String page, List<String> scopes) =>
      _reset.addAll([for (final s in scopes) (page, s)]);

  /// Page [page] of [release] goes from [view] with [values].
  void leave(
    Object view,
    ActiveRelease release,
    String page,
    ScopeModel model,
    Map<String, Object?> values,
  ) => _left[view] = (
    release: release,
    page: page,
    decls: model.byName,
    values: values,
  );

  /// The values page [page] of [release], whose state is [model], takes
  /// over in [view]: those its predecessor held in memory under the same
  /// declaration, unless their scope is reset. The device compares the
  /// declarations itself, so a value never outlives its meaning when the
  /// frame that said so was lost. Nothing in a release no dev session
  /// applied.
  Map<String, Object?> take(
    Object view,
    ActiveRelease release,
    String page,
    ScopeModel model,
  ) {
    final left = _left[view];
    _left[view] = null;
    if (left == null ||
        left.page != page ||
        !identical(release, _applied) ||
        identical(release, left.release)) {
      return const {};
    }
    final kept = <String, Object?>{};
    for (final d in model.decls) {
      final was = left.decls[d.name];
      if (was == null ||
          !_sameEntry(was, d) ||
          !left.values.containsKey(d.name) ||
          _reset.contains((page, _scope(d.name)))) {
        continue;
      }
      try {
        kept[d.name] = conformTo(d, left.values[d.name]);
      } on StateWriteException {
        // The fields of its named type changed: it starts from its default.
      }
    }
    return kept;
  }

  /// Whether [now] is the memory entry [was]: the compiler's own rule for a
  /// compatible scope.
  static bool _sameEntry(StateDecl was, StateDecl now) =>
      was.id == now.id &&
      was.typeExpr == now.typeExpr &&
      was.sensitive == now.sensitive &&
      !was.isComputed &&
      !now.isComputed &&
      was.persistence == Persistence.memory &&
      now.persistence == Persistence.memory;
}

/// The state scope of a page's entry [name], as the compiler's verdict
/// names it.
String _scope(String name) => 'page.$name';

/// The state scopes page [page], a document UUID, declares in [release];
/// none when the release has no such page.
Set<String> devPageScopes(ActiveRelease release, String page) {
  for (final b in release.record.bundles) {
    if (b.isApp) continue;
    try {
      for (final s
          in release.bundle(b.key).container.ofKind(SectionKind.page)) {
        if (PageRef.idOf(s) != page) continue;
        release.gate.check(s);
        final section = NodeSection.page(s);
        return {
          for (final e in section.page?.state ?? const <fbs.StateEntry>[])
            _scope(section.string(e.name)),
        };
      }
    } on PluxException {
      // A bundle that does not open shows no page and holds no state.
    }
  }
  return const {};
}
