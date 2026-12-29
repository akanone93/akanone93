// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'package:e2e_native/e2e_native.dart';
import 'package:flutter/widgets.dart';
import 'package:plux_flutter/plux_flutter.dart';

/// Starts Plux with the server named by `--dart-define`s, then the app.
///
/// A first argument is a deep link to enter by (NAV-008), for a desktop run;
/// without one the `PLUX_LINK` define is used.
Future<void> main(List<String> args) async {
  WidgetsFlutterBinding.ensureInitialized();
  final host = NativeHost();
  await Plux.initialize(configFromEnvironment(host));
  const defined = String.fromEnvironment('PLUX_LINK');
  final link = args.isNotEmpty ? args.first : defined;
  runApp(NativeApp(host: host, link: link.isEmpty ? null : Uri.parse(link)));
}
