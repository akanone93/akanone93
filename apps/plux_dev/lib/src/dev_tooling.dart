// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// The dev tools of the Dev app (DEV-030 to DEV-034, DEV-040): the pairing
/// controller, the node host, the overlay and the command handlers, wired
/// to one another.
library;

import 'package:flutter/foundation.dart' show FlutterExceptionHandler;
import 'package:flutter/material.dart';
import 'package:plux_dev/src/pairing_scanner.dart';
import 'package:plux_devtools/plux_devtools.dart';
import 'package:plux_flutter/plux_flutter.dart';
import 'package:plux_security/plux_security.dart';

/// Everything the dev tools share, created once per app.
final class DevTooling {
  /// Creates the tools. [rootKeys] are the development roots; [deviceName]
  /// is the device's name in the session's device list; with [keepAs], the
  /// app's name, the last dev bundles a session applies stay on the phone
  /// (DEV-004, ADR-0118); [scan] and [session] replace the camera and the
  /// runtime's pairing in tests.
  DevTooling({
    required List<PluxPublicKey> rootKeys,
    required this.navigatorKey,
    Future<String?> Function(NavigatorState navigator)? scan,
    String deviceName = '',
    String? keepAs,
    PluxDevSession? session,
    PluxDiagnostics? Function()? diagnostics,
    Future<Object?> Function()? sync,
  }) : _scan = scan ?? scanPairingCode,
       _diagnostics = diagnostics ?? _runtimeDiagnostics,
       sync = sync ?? Plux.sync,
       session =
           session ??
           PluxDevSession(
             devRootKeys: rootKeys,
             extensions: <String, DevCommandHandler>{},
             deviceName: deviceName,
             keepAs: keepAs,
           ) {
    // Back in the foreground, the dev channel connects at once rather than
    // after its backoff: the phone slept, or its cable was plugged back.
    _lifecycle = AppLifecycleListener(onResume: this.session.reconnectNow);
    this.session.extensions.addAll(
      devExtensions(
        host: host,
        sink: this.session.events,
        roots: () => const {},
        captureKey: captureKey,
        network: network,
      ),
    );
  }

  /// Reports [security]'s detections to the session and lets the session
  /// simulate one (DEV-001, ADR-0057).
  void attachSecurity(PluxSecurity security) {
    security.devEventSink = session.events;
    session.extensions['simulateSecurityDetection'] =
        pluxSecuritySimulateDetectionHandler(security);
  }

  /// The navigator the scan page opens on.
  final GlobalKey<NavigatorState> navigatorKey;

  /// This build's pairing with a dev session.
  final PluxDevSession session;

  /// The state of the overlays and the inspector.
  /// The release's source maps name each node's document path, for inspect
  /// mode and the problems a node reports (CMP-041, build log row 423).
  final DevNodeHost host = DevNodeHost(sourceMap: Plux.devSourcePointer);

  /// The network profile the tools simulate.
  final DevNetworkSimulation network = DevNetworkSimulation();

  /// The boundary `captureScreenshot` captures.
  final GlobalKey captureKey = GlobalKey();

  final PluxDiagnostics? Function() _diagnostics;

  /// The runtime's diagnostics (sync, release, problems) the dev sheet
  /// shows; null before the runtime runs.
  PluxDiagnostics? get diagnostics => _diagnostics();

  /// Runs a sync from the dev sheet.
  final Future<Object?> Function() sync;

  final Future<String?> Function(NavigatorState navigator) _scan;

  /// Scans a pairing QR code; null when the user gave up or no navigator is
  /// up.
  Future<String?> scan(BuildContext context) async {
    final navigator = navigatorKey.currentState;
    return navigator == null ? null : _scan(navigator);
  }

  /// The app under the tools: the layer that draws the inspector and the
  /// capture boundary. The diagnostics are on the dev sheet, not over the
  /// app.
  Widget wrap(Widget app) => DevNodeScope(
    host: host,
    child: DevToolsLayer(
      host: host,
      child: DevCaptureBoundary(captureKey: captureKey, child: app),
    ),
  );

  late final AppLifecycleListener _lifecycle;

  /// Releases the tools.
  Future<void> dispose() async {
    _lifecycle.dispose();
    await session.dispose();
    host.dispose();
  }
}

PluxDiagnostics? _runtimeDiagnostics() =>
    Plux.isInitialized ? Plux.diagnostics : null;

/// The Dev app's `FlutterError.onError`: Flutter's own report of a layout
/// or paint error first ([present], `FlutterError.presentError` by
/// default), then [report], which shows an error raised inside a Plux node
/// in Studio's console with the node, and one that names no render object
/// (a post-frame or handler assertion) with the route on screen (`DEV-020`,
/// build log row 471). Such errors reach only the host's handler, never
/// Plux's boundaries (`RT-020`, ADR-0031); without this, a page that fails
/// its layout stays blank with nothing in the console.
FlutterExceptionHandler devFlutterErrors({
  FlutterExceptionHandler? present,
  bool Function(FlutterErrorDetails details) report = Plux.reportFlutterError,
}) {
  final shown = present ?? FlutterError.presentError;
  return (details) {
    shown(details);
    report(details);
  };
}
