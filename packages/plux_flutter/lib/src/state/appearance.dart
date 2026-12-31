// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// The theme mode and the language that the actions `setThemeMode` and
/// `setLocale` change: those of the app whose graph runs, never another's.
library;

import 'package:flutter/material.dart' show ThemeMode;
import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:plux_flutter/src/l10n/locale_controller.dart';
import 'package:plux_flutter/src/state/providers.dart';

/// Changes how the pages of one container look.
final class PluxAppearance {
  /// Creates it over the container that [container] returns.
  const PluxAppearance(this.container);

  /// The container, or null while the runtime is not connected.
  final ProviderContainer? Function() container;

  /// Sets the language; null is the device's.
  void setLocale(Locale? locale) =>
      container()?.read(localeControllerProvider.notifier).request(locale);

  /// Sets light, dark or the system's setting.
  void setThemeMode(ThemeMode mode) {
    final c = container();
    if (c == null) return;
    final e = c.read(environmentProvider);
    c
        .read(environmentProvider.notifier)
        .replace(
          PluxEnvironment(
            application: e.application,
            locale: e.locale,
            themeMode: mode,
            brand: e.brand,
            consent: e.consent,
            user: e.user,
            authDelegate: e.authDelegate,
            authRevision: e.authRevision,
          ),
        );
  }
}
