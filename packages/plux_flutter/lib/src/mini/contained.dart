// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// The mark of a subtree that stays inside its own frame (HST-020).
library;

import 'package:flutter/widgets.dart';

/// Everything below belongs to a mini app: nothing it shows may leave the
/// area the host gave it, so no route or overlay goes to the host's own
/// navigator.
final class PluxContained extends InheritedWidget {
  /// Marks [child].
  const PluxContained({required super.child, super.key});

  /// Whether [context] lies in a mini app.
  static bool of(BuildContext context) =>
      context.getInheritedWidgetOfExactType<PluxContained>() != null;

  @override
  bool updateShouldNotify(PluxContained oldWidget) => false;
}
