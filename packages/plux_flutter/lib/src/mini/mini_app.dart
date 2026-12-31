// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// Mini apps: apps of others that run inside the host's app, each on its own
/// (HST-020, CR-0008, ADR-0157).
library;

import 'dart:async';
import 'dart:developer' as developer;
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:http/http.dart' as http;
import 'package:plux_flutter/src/core/boot.dart';
import 'package:plux_flutter/src/core/config.dart';
import 'package:plux_flutter/src/core/plux.dart';
import 'package:plux_flutter/src/core/plux_view.dart';
import 'package:plux_flutter/src/core/runtime.dart';
import 'package:plux_flutter/src/errors/plux_exception.dart';
import 'package:plux_flutter/src/mini/contained.dart';
import 'package:plux_flutter/src/mini/host_function.dart';
import 'package:plux_flutter/src/platform/platform_services.dart';
import 'package:plux_flutter/src/state/providers.dart';

/// Why a mini app ended.
enum PluxMiniAppEnd {
  /// The person closed it.
  closedByUser,

  /// The host closed it.
  closedByHost,

  /// The kill switch of the mini app's identifier is on in the host's app.
  stopped,
}

/// Who a mini app is and what the host grants it.
final class PluxMiniAppConfig {
  /// Creates the description of a mini app.
  const PluxMiniAppConfig({
    required this.appId,
    required this.name,
    required this.endpoint,
    required this.allows,
    this.rootKeys = const [],
    this.pins = const [],
    this.environment = 'production',
    this.channel = 'production',
    this.functions = const {},
    this.capabilities = const {},
    this.user,
    this.authDelegate,
    this.locale,
    this.themeMode = ThemeMode.system,
    this.httpClient,
    this.onError,
  });

  /// The mini app's own app identifier on its Plux server. The host's app
  /// stops the mini app with a plugin kill switch of this identifier.
  final String appId;

  /// Its name for people, which the host's frame shows.
  final String name;

  /// Its Plux server.
  final Uri endpoint;

  /// The keys its releases are signed with.
  final List<PluxPublicKey> rootKeys;

  /// The pins of its server (SEC-041).
  final List<String> pins;

  /// Its environment.
  final String environment;

  /// Its release channel.
  final String channel;

  /// The functions the host offers it, by the name its documents call.
  final Map<String, PluxHostFunction> functions;

  /// Whether the mini app may call a function now; asked before each call.
  final Future<bool> Function(String function, String permission) allows;

  /// The device APIs it may use (SEC-080); none unless the host names them.
  final Set<String> capabilities;

  /// The person, under an identifier that the host makes for this mini app
  /// alone, so that two mini apps cannot compare theirs.
  final PluxUser? user;

  /// Tokens for the mini app's own server, never the host's.
  final PluxAuthDelegate? authDelegate;

  /// Its first language; the device's when null.
  final Locale? locale;

  /// Light, dark or the system's setting.
  final ThemeMode themeMode;

  /// As `PluxConfig.httpClient`.
  final http.Client Function()? httpClient;

  /// Told of each problem the mini app has.
  final PluxErrorHandler? onError;
}

/// A mini app that runs. It has a runtime of its own: its releases, state,
/// stored data, keys, theme and events are separate from the host's and from
/// those of every other mini app.
final class PluxMiniApp {
  PluxMiniApp._(this.config, this._runtime, this._container, this.startup);

  static final Map<String, PluxMiniApp?> _open = {};
  static final RegExp _identifier = RegExp(
    r'^[A-Za-z0-9][A-Za-z0-9._-]{0,127}$',
  );

  /// Starts the mini app [config] describes. `Plux.initialize` comes first.
  /// It fails with a [StateError] when the mini app already runs or is
  /// stopped by the host's app.
  static Future<PluxMiniApp> open(PluxMiniAppConfig config) =>
      openWith(config, const RuntimeOverrides());

  /// [open] with test overrides; not part of the public API.
  static Future<PluxMiniApp> openWith(
    PluxMiniAppConfig config,
    RuntimeOverrides overrides,
  ) async {
    final host = Plux.container.read(pluxRuntimeProvider);
    if (host == null) throw StateError('call Plux.initialize() first');
    final id = config.appId;
    // The identifier names folders and keys: two that differ stay apart.
    if (!_identifier.hasMatch(id)) {
      throw ArgumentError.value(id, 'appId', 'is no identifier');
    }
    final key = id.toLowerCase();
    if (key == host.config.appId.toLowerCase() || _open.containsKey(key)) {
      throw StateError('the app $id already runs');
    }
    if (host.isPluginOff(id)) throw StateError('the mini app $id is stopped');
    _open[key] = null;
    final container = ProviderContainer();
    try {
      final folder = await _folder(host);
      final navigator = GlobalKey<NavigatorState>();
      late final PluxMiniApp app;
      final gate = HostFunctionGate(
        miniApp: id,
        miniAppName: config.name,
        functions: Map.unmodifiable(config.functions),
        allows: config.allows,
        present: (page) => app._present(page),
        clock: overrides.clock ?? DateTime.now,
      );
      final (rt, startup) = await bootRuntime(
        PluxConfig(
          appId: id,
          endpoint: config.endpoint,
          environment: config.environment,
          channel: config.channel,
          rootKeys: config.rootKeys,
          pins: config.pins,
          baseline: null,
          locale: config.locale,
          themeMode: config.themeMode,
          authDelegate: config.authDelegate,
          container: container,
          hostBuild: host.config.hostBuild,
          storageDirectory: folder,
          httpClient: config.httpClient,
          offerUssd: false,
          onError: config.onError,
          navigatorKey: navigator,
          nativeActions: gate.actions,
          devicePackages: host.config.devicePackages,
          widgetPackages: host.config.widgetPackages,
          functionEngine: host.config.functionEngine,
          allowedCapabilities: Set.unmodifiable(config.capabilities),
        ),
        container,
        overrides,
      );
      if (config.user case final user?) {
        final e = container.read(environmentProvider);
        container
            .read(environmentProvider.notifier)
            .replace(
              PluxEnvironment(
                locale: e.locale,
                themeMode: e.themeMode,
                consent: e.consent,
                user: user,
                authDelegate: e.authDelegate,
              ),
            );
      }
      app = PluxMiniApp._(config, rt, container, startup)
        .._navigator = navigator
        .._gate = gate
        .._watch(host);
      _open[key] = app;
      return app;
    } on Object {
      _open.remove(key);
      container.dispose();
      rethrow;
    }
  }

  /// Removes everything the mini app [appId] stored on this device: its
  /// releases, state, data and caches. It must be closed.
  static Future<void> erase(String appId) async {
    if (!_identifier.hasMatch(appId)) {
      throw ArgumentError.value(appId, 'appId', 'is no identifier');
    }
    if (_open.containsKey(appId.toLowerCase())) {
      throw StateError('close the mini app $appId first');
    }
    final host = Plux.container.read(pluxRuntimeProvider);
    if (host == null) throw StateError('call Plux.initialize() first');
    // Holds the name, so that nothing starts on what is being removed.
    _open[appId.toLowerCase()] = null;
    try {
      final folder = Directory('${await _folder(host)}/$appId');
      if (folder.existsSync()) await folder.delete(recursive: true);
    } finally {
      _open.remove(appId.toLowerCase());
    }
  }

  static Future<String> _folder(PluxRuntime host) async {
    final base =
        host.config.storageDirectory ?? await platformStorageDirectory();
    return '$base/mini-apps';
  }

  /// The mini apps that run.
  static List<PluxMiniApp> get running =>
      List.unmodifiable(_open.values.nonNulls);

  /// Who it is.
  final PluxMiniAppConfig config;

  /// How its start went: whether a release can be shown.
  final PluxStartup startup;

  final PluxRuntime _runtime;
  final ProviderContainer _container;
  late final GlobalKey<NavigatorState> _navigator;
  late final HostFunctionGate _gate;
  late final void Function() _unwatch;
  final Completer<PluxMiniAppEnd> _ended = Completer();
  final Set<Route<Object>> _pages = {};

  /// Where the frame is on screen; the pages of the host open above it.
  BuildContext? _frame;

  /// What it reads and writes its state through, for tests.
  @visibleForTesting
  ProviderContainer get container => _container;

  /// Completes when the mini app ends, with the reason.
  Future<PluxMiniAppEnd> get ended => _ended.future;

  void _watch(PluxRuntime host) {
    void look() {
      if (host.isPluginOff(config.appId)) {
        unawaited(_end(PluxMiniAppEnd.stopped));
      }
    }

    host.control.addListener(look);
    _unwatch = () => host.control.removeListener(look);
    // A switch may have come while the mini app started.
    look();
  }

  /// Ends the mini app: its pages go, its calls to the host are cancelled and
  /// its stores are closed. What it stored stays for the next time.
  Future<void> close() => _end(PluxMiniAppEnd.closedByHost);

  Future<void> _end(PluxMiniAppEnd why) async {
    if (_ended.isCompleted) return;
    _ended.complete(why);
    _gate.close();
    _unwatch();
    // Pages of the host that the mini app opened go with it.
    for (final page in _pages.toList()) {
      if (page.isActive) page.navigator?.removeRoute(page);
    }
    // One frame, so that the view is gone before what it reads.
    if (_frame != null) {
      WidgetsBinding.instance.scheduleFrame();
      await WidgetsBinding.instance.endOfFrame;
    }
    _runtime.disconnect();
    _container.dispose();
    try {
      await _runtime.dispose();
    } on Object catch (e) {
      developer.log('a mini app ended with ${e.runtimeType}', name: 'plux');
    } finally {
      _open.remove(config.appId.toLowerCase());
    }
  }

  /// Calls a host function as the mini app does, for tests.
  @visibleForTesting
  Future<Object?> callHost(String name, Map<String, Object?> input) =>
      _gate.call(name, input);

  Future<Object?> _present(Widget Function(BuildContext context) page) async {
    final frame = _frame;
    if (frame == null || !frame.mounted) {
      throw StateError('the mini app is not on screen');
    }
    final route = MaterialPageRoute<Object>(
      fullscreenDialog: true,
      builder: (context) => Column(
        children: [
          _Caller(name: config.name),
          Expanded(
            // The caller's line stands under the status bar already.
            child: MediaQuery.removePadding(
              context: context,
              removeTop: true,
              child: Builder(builder: page),
            ),
          ),
        ],
      ),
    );
    _pages.add(route);
    try {
      // A page that is removed rather than closed never answers, so the end of
      // the mini app does.
      return await Future.any<Object?>([
        Navigator.of(frame, rootNavigator: true).push(route),
        ended.then((_) => null),
      ]);
    } finally {
      _pages.remove(route);
    }
  }
}

/// The line above a page of the host that says which mini app asked for it.
final class _Caller extends StatelessWidget {
  const _Caller({required this.name});

  final String name;

  @override
  Widget build(BuildContext context) => Material(
    color: Theme.of(context).colorScheme.surfaceContainerHighest,
    child: SafeArea(
      bottom: false,
      child: SizedBox(
        width: double.infinity,
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 8),
          child: Text(name, maxLines: 1, overflow: TextOverflow.ellipsis),
        ),
      ),
    ),
  );
}

/// A mini app on screen, in the host's frame with its name and a button that
/// closes it. The mini app cannot draw outside of the area below the frame.
final class PluxMiniAppView extends StatefulWidget {
  /// Shows [app].
  const PluxMiniAppView({
    required this.app,
    super.key,
    this.onEnded,
    this.unavailable,
  });

  /// The mini app.
  final PluxMiniApp app;

  /// Told once when the mini app ends; the host then leaves the page.
  final void Function(PluxMiniAppEnd why)? onEnded;

  /// Shown when no release of the mini app can be shown.
  final Widget Function(BuildContext context, PluxException? error)?
  unavailable;

  @override
  State<PluxMiniAppView> createState() => _PluxMiniAppViewState();
}

final class _PluxMiniAppViewState extends State<PluxMiniAppView> {
  bool _over = false;

  @override
  void initState() {
    super.initState();
    final app = widget.app;
    unawaited(
      app.ended.then((why) {
        if (!mounted) return;
        setState(() => _over = true);
        widget.onEnded?.call(why);
      }),
    );
  }

  @override
  void dispose() {
    if (identical(widget.app._frame, context)) widget.app._frame = null;
    super.dispose();
  }

  Future<void> _back() async {
    final navigator = widget.app._navigator.currentState;
    if (navigator != null && await navigator.maybePop()) return;
    await widget.app._end(PluxMiniAppEnd.closedByUser);
  }

  @override
  Widget build(BuildContext context) {
    final app = widget.app;
    if (_over) return const SizedBox.shrink();
    app._frame = context;
    return PopScope<Object?>(
      canPop: false,
      onPopInvokedWithResult: (popped, _) {
        if (!popped) unawaited(_back());
      },
      child: Column(
        children: [
          AppBar(
            automaticallyImplyLeading: false,
            title: Text(app.config.name),
            actions: [
              CloseButton(
                onPressed: () =>
                    unawaited(app._end(PluxMiniAppEnd.closedByUser)),
              ),
            ],
          ),
          Expanded(
            child: ClipRect(
              child: UncontrolledProviderScope(
                container: app._container,
                child: PluxContained(
                  child: HeroControllerScope.none(
                    child: ScaffoldMessenger(
                      child: Navigator(
                        key: app._navigator,
                        onGenerateRoute: (_) => MaterialPageRoute<Object?>(
                          builder: (context) =>
                              _Entry(app: app, unavailable: widget.unavailable),
                        ),
                      ),
                    ),
                  ),
                ),
              ),
            ),
          ),
        ],
      ),
    );
  }
}

/// The mini app's entry page, once a release names one.
final class _Entry extends StatelessWidget {
  const _Entry({required this.app, required this.unavailable});

  final PluxMiniApp app;
  final Widget Function(BuildContext context, PluxException? error)?
  unavailable;

  @override
  Widget build(BuildContext context) => ValueListenableBuilder<String?>(
    valueListenable: app._runtime.entryRoute,
    builder: (context, route, _) => route == null
        ? unavailable?.call(context, app.startup.error) ??
              const SizedBox.shrink()
        : PluxView(route),
  );
}
