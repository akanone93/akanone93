// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// The percent a screen reader hears for a slider or a progress indicator.
///
/// Flutter's default text is `'${(v * 100).round()}%'`, which is wrong for
/// every locale whose percent format differs (German "27 %" with a no-break
/// space, Arabic, Amharic). These helpers write the same number with the
/// locale data in scope and fall back to Flutter's text when there is none.
library;

import 'package:flutter/widgets.dart';
import 'package:plux_flutter/src/l10n/l10n.dart';
import 'package:plux_flutter/src/l10n/scope.dart';

/// The percent text of [fraction] (0 to 1) at [context], or null when no
/// locale data is in scope (Flutter then writes its own text).
String? _percent(BuildContext context, double fraction) {
  final data = PluxLocaleScope.dataOf(context);
  if (data == null) return null;
  final whole = (fraction * 100).round();
  return data.formatPercent(
    PluxDecimal.parse((whole / 100).toStringAsFixed(2)),
  );
}

/// The `semanticsValue` of a progress indicator: [document] when the
/// document sets one, else the locale's percent of the determinate [value].
String? progressSemanticsValue(
  BuildContext context,
  double? value,
  String? document,
) {
  if (document != null || value == null) return document;
  return _percent(context, value);
}

/// The `semanticFormatterCallback` of a slider over `[min, max]`, or null
/// (Flutter's default) when no locale data is in scope. The callback gets
/// the slider's own value, as Flutter's does.
String Function(double)? sliderSemanticFormatter(
  BuildContext context,
  double min,
  double max,
) {
  if (PluxLocaleScope.dataOf(context) == null) return null;
  return (double v) {
    final span = max - min;
    final fraction = span == 0 ? 0.0 : (v - min) / span;
    return _percent(context, fraction) ?? '${(fraction * 100).round()}%';
  };
}
