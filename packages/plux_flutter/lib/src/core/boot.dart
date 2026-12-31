// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// The start of a runtime in a container of its own: the host's, and that of
/// each mini app (HST-020).
library;

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:plux_flutter/src/core/config.dart';
import 'package:plux_flutter/src/core/runtime.dart';
import 'package:plux_flutter/src/state/providers.dart';

/// Starts a runtime with [config] and connects it to [container].
Future<(PluxRuntime, PluxStartup)> bootRuntime(
  PluxConfig config,
  ProviderContainer container,
  RuntimeOverrides overrides,
) async {
  final (rt, startup) = await PluxRuntime.start(config, overrides: overrides);
  container.read(pluxRuntimeProvider.notifier).set(rt);
  rt.environment = () => container.read(environmentProvider);
  rt.connect(container);
  // A reconstruction shows the page as the device presented it (SEC-142).
  final moment = rt.reconstructionMoment;
  container
      .read(environmentProvider.notifier)
      .replace(
        PluxEnvironment(
          locale: moment?.localeValue ?? config.locale,
          themeMode: moment?.themeMode ?? config.themeMode,
          brand: config.brand,
          consent: config.consent,
          authDelegate: config.authDelegate,
        ),
      );
  return (rt, startup);
}
