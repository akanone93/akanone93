// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'package:e2e_native/e2e_native.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/plux_flutter.dart';

// The runtime's harness: a runtime started on signed bundles against its
// test server on the loopback interface.
import '../../../packages/plux_flutter/test/support/harness.dart';

export '../../../packages/plux_flutter/test/support/compile.dart';
export '../../../packages/plux_flutter/test/support/harness.dart';

/// The routing conformance project, whose pages the native app opens.
Map<String, List<int>> get routing => Harness.goldens.bundles;

/// Starts the runtime for [host] from the routing project's signed baseline.
Future<PluxStartup> startNative(Harness h, NativeHost host) => h.startFrom(
  Harness.goldens.bundles['routing/routing.pxb']!,
  {'nav': Harness.goldens.bundles['routing/nav.pxb']!},
  authDelegate: host,
  navigatorKey: host.navigatorKey,
  nativeRoutes: host.nativeRoutes,
  nativeSlots: host.nativeSlots,
  nativeActions: host.nativeActions,
);

/// Starts the runtime and shows the app, entered by [link].
Future<void> pumpNative(
  WidgetTester tester,
  Harness h,
  NativeHost host, {
  Uri? link,
}) async {
  tester.view
    ..physicalSize = const Size(800, 1600)
    ..devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  await tester.runAsync(() => startNative(h, host));
  await tester.pumpWidget(NativeApp(host: host, link: link));
  await rest(tester);
}

/// Lets the runtime's work and the animations finish.
Future<void> rest(WidgetTester tester) async {
  await settle(tester);
  await tester.pumpAndSettle();
  await settle(tester);
}

/// Taps the reachable widget that shows [label].
Future<void> tap(WidgetTester tester, String label) async {
  await tester.tap(find.text(label).hitTestable());
  await rest(tester);
}

/// The system's Back button.
Future<void> back(WidgetTester tester) async {
  await tester.binding.handlePopRoute();
  await rest(tester);
}

/// The reachable widgets that show [text].
Finder shown(String text) => find.text(text).hitTestable();
