// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// The host API (HST-001, spec Appendix I): one entry point for a host app
/// to start the runtime, sync, open pages and set what Plux renders with.
library;

import 'dart:async';
import 'dart:typed_data';

import 'package:flutter/foundation.dart' show ValueListenable;
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:plux_flutter/src/core/app_state.dart';
import 'package:plux_flutter/src/core/config.dart';
import 'package:plux_flutter/src/core/host_events.dart';
import 'package:plux_flutter/src/core/runtime.dart';
import 'package:plux_flutter/src/devtools_api/dev_channel.dart'
    show DevPairingCode, DevPairingLink;
import 'package:plux_flutter/src/devtools_api/dev_kept.dart';
import 'package:plux_flutter/src/devtools_api/dev_nodes.dart'
    show devNodeOfError, flutterErrorSummary, renderObjectOfError;
import 'package:plux_flutter/src/devtools_api/dev_pairing.dart';
import 'package:plux_flutter/src/devtools_api/dev_preview.dart';
import 'package:plux_flutter/src/devtools_api/dev_session.dart'
    show DevCommandHandler, kPluxDevtools;
import 'package:plux_flutter/src/devtools_api/diagnostics.dart';
import 'package:plux_flutter/src/errors/plux_exception.dart';
import 'package:plux_flutter/src/l10n/locale_controller.dart';
import 'package:plux_flutter/src/navigation/delegate.dart';
import 'package:plux_flutter/src/navigation/plux_page.dart';
import 'package:plux_flutter/src/platform/platform_services.dart'
    show PlatformSecretStore, platformStorageDirectory;
import 'package:plux_flutter/src/pxl/types.dart';
import 'package:plux_flutter/src/reconstruction/reconstruction.dart';
import 'package:plux_flutter/src/render/renderer.dart';
import 'package:plux_flutter/src/sealed/application_security.dart';
import 'package:plux_flutter/src/sealed/application_session.dart';
import 'package:plux_flutter/src/security/device_keys.dart'
    show PluxConfirmationKey;
import 'package:plux_flutter/src/state/providers.dart';
import 'package:plux_flutter/src/store/kv_store.dart' show SecretStore;
import 'package:plux_flutter/src/sync/push_token.dart';
import 'package:plux_flutter/src/sync/sync_event.dart';

/// The Plux runtime's host API.
///
/// ```dart
/// await Plux.initialize(PluxConfig(appId: 'acme-mobile', endpoint: Uri.parse('https://plux.acme.example')));
/// runApp(const MyApp());
/// // anywhere: PluxView('loan-calculator'), or
/// await Plux.open(context, 'loan-calculator', params: {'productId': 'personal-12m'});
/// ```
///
/// The runtime is one per app process, as the host API's static shape
/// implies (Appendix I): it is set only by [initialize] and cleared only
/// by [dispose].
abstract final class Plux {
  static PluxRuntime? _runtime;
  static ProviderContainer? _container;
  static bool _ownsContainer = false;

  /// Starts the runtime (RT-004, SYN-003). With a cached or embedded
  /// release it returns without waiting for the network unless the startup
  /// policy says to; with neither, it waits for the first sync, and the
  /// result says whether pages can render.
  static Future<PluxStartup> initialize(PluxConfig config) =>
      initializeWith(config, const RuntimeOverrides());

  /// [initialize] with test overrides; not part of the public API.
  static Future<PluxStartup> initializeWith(
    PluxConfig config,
    RuntimeOverrides overrides,
  ) async {
    if (_runtime != null) {
      throw StateError(
        'Plux is already initialized; call Plux.dispose() first',
      );
    }
    final container =
        config.container ??
        ProviderContainer(
          parent: config.parentContainer,
          overrides: config.parentContainer == null
              ? const []
              : pluxScopedProviders,
        );
    final (rt, startup) = await PluxRuntime.start(config, overrides: overrides);
    _runtime = rt;
    _container = container;
    _ownsContainer = config.container == null;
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
    rt.onApplicationUser = _applicationUser;
    if (config.application?.session != null) {
      unawaited(
        rt.applicationUser().then((user) {
          if (user.signedIn && identical(_runtime, rt)) {
            return _applicationUser(user);
          }
        }, onError: (Object _) {}),
      );
    }
    rt.attachSecurity();
    // The release's locale is parsed by the first page that is built, which
    // waits for it (I18N-005): nothing else reads it, so a start that shows
    // no page does not pay for it, and one that does pays once, there.
    return startup;
  }

  /// Whether the runtime is running.
  static bool get isInitialized => _runtime != null;

  /// The moment a reconstruction shows (SEC-142), once its release has been
  /// verified; null outside reconstruction mode and when verification
  /// failed. `PluxReconstructionView` shows it.
  static PluxReconstructionMoment? get reconstruction =>
      _runtime?.reconstructionMoment;

  static PluxRuntime get _rt =>
      _runtime ?? (throw StateError('call Plux.initialize() first'));

  /// The Riverpod container Plux uses (RT-003).
  static ProviderContainer get container =>
      _container ?? (throw StateError('call Plux.initialize() first'));

  /// Syncs every plugin now (SYN-002); a sync in progress is joined.
  /// Awaiting it gives the result, which says whether a new release was
  /// staged; [SyncRun.progress] carries this run's events, and
  /// [syncEvents] those of every run.
  static SyncRun sync() => _rt.sync();

  /// The typed sync events (SYN-013).
  static Stream<SyncEvent> get syncEvents => _rt.events;

  /// What debugging tools such as `plux_devtools` show: reported problems,
  /// the active release and the sync status. Empty in release builds.
  static PluxDiagnostics get diagnostics => _rt.diagnostics;

  /// The public key that signs what the user confirms, or null while the
  /// device has none (ADR-0145): for an application that checks the
  /// signatures itself and registers the key first.
  static Future<PluxConfirmationKey?> confirmationKey() =>
      _rt.confirmationKey();

  /// The document path of node [index] of section [section] in the active
  /// release's development bundles (CMP-041, DEV-030), or null without one:
  /// the lookup a host's device tools give their node host, so inspect mode
  /// and the problems a node reports name the node in Studio (build log row
  /// 423).
  static String? devSourcePointer(String section, int index) =>
      _runtime?.active.value?.sourcePointer(section, index);

  /// Reports an error that Flutter gave the host's `FlutterError.onError`,
  /// so a dev session shows it in Studio's console (`DEV-020`, build log
  /// rows 390 and 471):
  ///
  /// - one raised inside a Plux node, such as a layout or paint error that
  ///   names the render object it was processing, as `PLX-4001` with the
  ///   node's path;
  /// - in builds with the device tools (`kPluxDevtools`), one that names
  ///   no render object, so where it was raised is unknown — an assertion
  ///   in a post-frame callback, such as a Scrollbar's check of its
  ///   controller, or one thrown from a gesture or focus handler — as
  ///   `PLX-4001` with the route on screen, to the diagnostics a dev session
  ///   reads only (not to telemetry or `PluxConfig.onError`).
  ///
  /// An error that names a render object outside every node is the host's
  /// and is left to it. The same error for the same node or route is
  /// reported once per release, however often Flutter reports it; the
  /// message is the summary of a Flutter error or an assertion, and only
  /// the type of any other error, whose text may hold the app's data
  /// (`SEC-092`). Plux never sets `FlutterError.onError` itself; a host
  /// calls this from its own handler (`RT-020`, ADR-0031). Nodes are known
  /// on screen only in builds with the device tools. Returns whether the
  /// error was raised inside a node; false before [initialize].
  static bool reportFlutterError(FlutterErrorDetails details) {
    final rt = _runtime;
    if (rt == null) return false;
    final node = devNodeOfError(details);
    if (node != null) {
      // A dev bundle's source map names the node's document path, which
      // Studio places on the canvas (CMP-041, build log row 423); a node of
      // a component is placed at the component's instance (row 500).
      final docPath = node.placed.documentPath;
      rt.reportFlutterProblem(
        PluxException(
          PluxErrorCode.nodeBuildFailed,
          'node ${node.documentPath}: ${flutterErrorSummary(details)}',
          details: {
            'node': node.info.path,
            if (docPath != node.info.path) 'docPath': docPath,
          },
        ),
      );
      return true;
    }
    if (!kPluxDevtools || renderObjectOfError(details) != null) return false;
    final route = rt.routeOnScreen;
    rt.reportFlutterProblem(
      PluxException(
        PluxErrorCode.nodeBuildFailed,
        '${route.isEmpty ? 'outside a page' : 'route $route'}: '
        '${flutterErrorSummary(details)}',
        details: {if (route.isNotEmpty) 'route': route},
      ),
      devOnly: true,
    );
    return false;
  }

  /// Opens the page [route] by its app-wide name only, wherever it is
  /// (NAV-003): pushed on the navigator of [context], or presented as a
  /// dialog or bottom sheet when its page kind says so, through the
  /// navigation delegate. Completes when the page pops, with its result in
  /// the JSON form of its declared type when that is a [T]; another value
  /// is reported and completes with null. An unknown name shows the
  /// not-found page and reports `PLX-4100` (NAV-011); parameters are
  /// checked on entry (NAV-007).
  static Future<T?> open<T extends Object?>(
    BuildContext context,
    String route, {
    Map<String, Object?> params = const {},
  }) => _rt.router.open<T>(context, route, params);

  /// The page [route] for a declarative `Navigator.pages` list (NAV-006).
  static PluxPage<T> pageFor<T>(
    String route, {
    Map<String, Object?> params = const {},
    LocalKey? key,
  }) => PluxPage<T>(
    router: _rt.router,
    route: route,
    params: params,
    key: key ?? ValueKey(route),
  );

  /// Resolves the route a URL names, for router adapters such as
  /// `plux_go_router` (ADR-0040): each value of [query] is converted by the
  /// route's declared parameter type, as a deep link's is, names the route
  /// does not declare are left out, and the route's guards run. Completes
  /// with the route to show: the route itself, a redirect's target, or the
  /// fallback of a refused route. Text that does not convert shows the
  /// page's error fallback on entry (`PLX-4101`).
  static Future<PluxRouteSpec> resolveLocation(
    String route, {
    Map<String, String> query = const {},
  }) => _rt.resolveLocation(route, query);

  /// Opens the page [link] names through the app's deep links (NAV-008):
  /// `https://<host>/p/<route-name>?…`, or a path pattern of the app
  /// document's `navigation.deepLinks`, on one of its hosts or custom
  /// schemes. The route's guards run first; parameters are converted by
  /// their declared types. Completes with whether a route opened: false,
  /// reported, for a link nothing maps (`PLX-4103`) or without
  /// `PluxConfig.navigatorKey` (`PLX-4102`).
  static Future<bool> handleDeepLink(Uri link) => _rt.handleDeepLink(link);

  /// Opens the page a notification names (NAV-008): the host's push SDK
  /// calls this when the user opens a notification, with its data payload,
  /// whose payload key (`plux` unless the app document names another)
  /// holds `{"route": …, "params": {…}}`, as an object or JSON text. A
  /// notification of Plux that an action waits for the user (`plux: approval`,
  /// USSD-028) opens no page: the action is shown over the one there is. Plux
  /// ships no push SDK. Completes as [handleDeepLink] does.
  static Future<bool> handlePushPayload(Map<String, Object?> payload) =>
      _rt.handlePushPayload(payload);

  /// Gives the server the token of this device's push service, so that a
  /// silent push can ask for a control check (SYN-060); null has the server
  /// forget it. Call it at every start with the token the host's push SDK
  /// holds, and again when the SDK reports a new one. It waits for the
  /// device's registration and for the network by itself, and does nothing on
  /// a server without silent push. The messages that arrive then go to
  /// [handleSilentPush].
  static Future<void> setPushToken(PluxPushToken? token) =>
      _rt.setPushToken(token);

  /// Handles the data message of a silent push (SYN-060, Q22): the host's
  /// push SDK passes the payload of a message that arrived without a
  /// notification. One that carries the Plux marker (`plux: control`) asks
  /// for an immediate check of the control document. One that says that an
  /// action the user started by phone waits for them (`plux: approval`,
  /// USSD-028) shows it, also when it arrives with its notification while the
  /// app is open. Anything else is none of Plux's business and is ignored.
  /// Plux ships no push SDK and sends nothing itself. Completes with whether a
  /// check ran.
  static Future<bool> handleSilentPush(Map<String, dynamic> payload) =>
      _rt.handleSilentPush(payload);

  /// The typed events plugins emit with `emitHostEvent` (HST-013).
  static Stream<PluxHostEvent> get events => _rt.hostEvents;

  /// The host events named [name] (HST-013, ADR-0023).
  static Stream<PluxHostEvent> eventsNamed(String name) =>
      events.where((e) => e.name == name);

  /// The value of the app's feature flag [name] in the active release, in
  /// the JSON form of its type when that is a [T]; null before a release
  /// is active, for an undeclared flag or another type (ABT-006). Plugins
  /// read the same value as `flags.<name>`; `plux codegen` writes typed
  /// getters over it (HST-030).
  static T? flag<T>(String name) {
    final release = _rt.active.value;
    final renderer = _rt.renderer;
    if (release == null || renderer is! PluxRenderer) return null;
    final value = toJson(renderer.flagsRoot(release)[name]);
    return value is T ? value : null;
  }

  /// A handle on the exposed app state entry [name] (HST-021, ADR-0023):
  /// read, write and watch it; `plux codegen` writes typed accessors over
  /// it (HST-030).
  static PluxState<T> state<T>(String name) => PluxState<T>(name, container);

  /// Sends host event [name] into Plux with [payload] in its JSON form
  /// (HST-013): the triggers that handle it run. Completes with false,
  /// reported with PLX-5307, when nothing accepts it: the app does not
  /// declare the event for the host to send, or no trigger handles it. A
  /// payload without the declared fields and types is refused the same
  /// way, reported with PLX-5500 (the app bundle's `hostEvents` give the
  /// types). `plux codegen` writes typed senders over it.
  static Future<bool> sendEvent(
    String name, [
    Map<String, Object?> payload = const {},
  ]) async {
    final rt = _rt;
    final sink = rt.hostEventSink;
    final converted = fromHost(payload) as Map<String, Object?>;
    try {
      if (sink != null && sink.deliver(PluxHostEvent(name, converted))) {
        return true;
      }
    } on PluxException catch (e) {
      rt.reportProblem(e);
      return false;
    }
    rt.reportProblem(
      PluxException(
        PluxErrorCode.hostEventRefused,
        sink == null
            ? 'no trigger handles host event $name'
            : 'host event $name is not declared for the host to send, or nothing handles it',
        details: {'event': name},
      ),
    );
    return false;
  }

  /// Tells Plux whether the device has a network (decision D13: Plux
  /// depends on no connectivity package). While it is `false`,
  /// offline-capable mutations are queued without trying the server and
  /// streams wait to reconnect; when it becomes `true`, the queued
  /// mutations replay in order and the streams reconnect at once. Without
  /// this call the outbox still replays when the app resumes, after any
  /// request that succeeds, and on a backoff timer (DAT-020, DAT-012).
  static void setNetworkAvailable(bool available) =>
      _rt.setNetworkAvailable(available);

  /// Removes the data Plux keeps on the device for this app (HST-001,
  /// DB-008): session, persisted and secure state with the stores' keys,
  /// every cached data-source response, and the local database — the
  /// collections' records, the key-value entries and the database's key;
  /// app and plugin state start again from their defaults. Pages already
  /// shown keep their in-memory values until they close. Hosts call it on
  /// logout or when the account changes.
  ///
  /// With [plugin], only that plugin's local database data — its private
  /// collections' records and its key-value entries — is removed; the
  /// app's shared collections, state and caches stay.
  static Future<void> wipeData({String? plugin}) async {
    final rt = _rt;
    if (plugin != null) return rt.database.wipe(plugin: plugin);
    await rt.statePersistence.wipe();
    // Cached responses go too, so the next user never sees them.
    await rt.clearDataCache();
    await rt.database.wipe();
    final c = container;
    c.read(appStateProvider.notifier).restart();
    final keys = [
      for (final b in rt.active.value?.record.bundles ?? const <Never>[]) b.key,
    ];
    for (final key in keys) {
      if (key.isNotEmpty && c.exists(pluginStateProvider(key))) {
        c.read(pluginStateProvider(key).notifier).restart();
      }
    }
  }

  /// Shows pages the session with the application, after what the last user
  /// left is gone (SEC-111).
  static Future<void> _applicationUser(ApplicationUser user) async {
    if (user.changed) await wipeData();
    _environment(
      (e) => PluxEnvironment(
        application: user,
        locale: e.locale,
        themeMode: e.themeMode,
        brand: e.brand,
        consent: e.consent,
        user: e.user,
        authDelegate: e.authDelegate,
        authRevision: e.authRevision + 1,
      ),
    );
  }

  /// The public half of the key that signs this device's calls to the
  /// application (SEC-110), for the application's enrolment of the device;
  /// null when `PluxConfig.application` asks for none. The first call may
  /// register the device with the Plux server.
  static Future<PluxRequestKey?> requestKey() async {
    final key = await _rt.requestKey();
    return key == null
        ? null
        : PluxRequestKey(
            publicKey: Uint8List.fromList([4, ...key.x, ...key.y]),
            thumbprint: key.thumbprint,
          );
  }

  static void _environment(PluxEnvironment Function(PluxEnvironment) f) {
    final n = container.read(environmentProvider.notifier);
    n.replace(f(container.read(environmentProvider)));
  }

  /// Sets the locale of Plux pages; null follows the host (I18N-005). A
  /// locale the active release has no translations for is reported
  /// (PLX-4400) and the locale stays as it was.
  static void setLocale(Locale? locale) =>
      container.read(localeControllerProvider.notifier).request(locale);

  /// Sets light, dark or the system setting (THM-002).
  static void setThemeMode(ThemeMode mode) => _environment(
    (e) => PluxEnvironment(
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

  /// Selects a white-label brand overlay, or none (THM-003).
  static void setBrand(String? brand) => _environment(
    (e) => PluxEnvironment(
      application: e.application,
      locale: e.locale,
      themeMode: e.themeMode,
      brand: brand,
      consent: e.consent,
      user: e.user,
      authDelegate: e.authDelegate,
      authRevision: e.authRevision,
    ),
  );

  /// Records the user's consent (SEC-161).
  static void setConsent(PluxConsent consent) {
    // Telemetry follows at once; withdrawing a category deletes its
    // buffered events (ADR-0034).
    _rt.telemetry.consent = consent;
    _rt.replay.consent = consent;
    _environment(
      (e) => PluxEnvironment(
        application: e.application,
        locale: e.locale,
        themeMode: e.themeMode,
        brand: e.brand,
        consent: consent,
        user: e.user,
        authDelegate: e.authDelegate,
        authRevision: e.authRevision,
      ),
    );
  }

  /// Sets the pseudonymous user and targeting attributes (HST-011).
  static void setUserContext(PluxUser? user) => _environment(
    (e) => PluxEnvironment(
      application: e.application,
      locale: e.locale,
      themeMode: e.themeMode,
      brand: e.brand,
      consent: e.consent,
      user: user,
      authDelegate: e.authDelegate,
      authRevision: e.authRevision,
    ),
  );

  /// Sets the delegate that supplies the end user's token (HST-010).
  static void setAuthDelegate(PluxAuthDelegate? delegate) {
    _environment(
      (e) => PluxEnvironment(
        application: e.application,
        locale: e.locale,
        themeMode: e.themeMode,
        brand: e.brand,
        consent: e.consent,
        user: e.user,
        authDelegate: delegate,
        authRevision: e.authRevision,
      ),
    );
    _runtime?.authChanged();
  }

  /// Tells Plux that the auth delegate's sign-in changed: the user signed
  /// in or out with the same delegate. A page its guards decided in place —
  /// a shell tab's first page, a `PluxView` — runs them again and shows what
  /// they decide now, as it does when [setAuthDelegate] or [setUserContext]
  /// changes the delegate or the user context (NAV-009, build log row 495).
  static void notifyAuthChanged() {
    _environment(
      (e) => PluxEnvironment(
        application: e.application,
        locale: e.locale,
        themeMode: e.themeMode,
        brand: e.brand,
        consent: e.consent,
        user: e.user,
        authDelegate: e.authDelegate,
        authRevision: e.authRevision + 1,
      ),
    );
    _runtime?.authChanged();
  }

  /// The app's entry route in the release pages render from, or null while
  /// there is none or the app names none (SCH-025). It follows the release:
  /// a sync, a revert or a dev bundle that changes it changes it here. A host
  /// that opens the app at its entry screen, such as the Plux Dev app, waits
  /// for it.
  static ValueListenable<String?> get entryRoute => _rt.entryRoute;

  /// The shell and tab of the active release whose tab starts at [route]
  /// (NAV-005), or null when no tab does or there is no release yet. A host
  /// that opens the app at its entry route shows it in that shell, with its
  /// tab bar, so the app's `switchTab` steps have a shell to select in
  /// (build log row 383).
  static ({String shell, String tab})? shellTabOf(String route) =>
      _rt.shellTabOf(route);

  /// Pairs this app with the dev session of [linkOrCode]: the scanned or
  /// pasted `plux-dev://pair?...` link, or the short code `plux dev` prints
  /// beside it (`DEV-040`, `DEV-002`). A code pairs against the server this
  /// runtime talks to. [devRootKeys] are the development keys the host
  /// pinned; production keys are never accepted for dev bundles. Throws a
  /// [StateError] in a build without devtools (`DEV-050`) and a
  /// [FormatException] for text that is neither a pairing link nor a code,
  /// or a link that names another server. `plux_devtools` wraps this.
  ///
  /// With [keepAs], the app's name, the last dev bundle set applied stays
  /// on the device after the session, sealed, and [openKeptDevApp] opens it
  /// again without one; the Plux Dev app keeps (`DEV-004`, ADR-0118). Without
  /// it the overlay is discarded when the session ends, and the active
  /// release shows again.
  static Future<PluxDevPairing> pairDevSession(
    String linkOrCode, {
    required List<PluxPublicKey> devRootKeys,
    Map<String, DevCommandHandler> extensions = const {},
    String deviceName = '',
    String? keepAs,
  }) async {
    if (!kPluxDevtools) {
      throw StateError('the dev channel is not part of this build');
    }
    return _rt.pairDevSession(
      DevPairingCode.tryParse(linkOrCode) ?? DevPairingLink.parse(linkOrCode),
      devRootKeys: devRootKeys,
      extensions: extensions,
      deviceName: deviceName,
      keepAs: keepAs,
    );
  }

  /// Opens the dev bundles a dev session left for this app, kept with
  /// [pairDevSession]'s `keepAs` (`DEV-004`, ADR-0118): verified again under
  /// [devRootKeys] — the development key the host trusts for the app —
  /// before anything is parsed (`SEC-052`), they become the release pages
  /// render from, without a session; state, data and actions run as in one.
  /// Returns what opened, or null when nothing is kept. Throws a
  /// [PluxException]: `PLX-9230` when the kept set does not verify (it is
  /// deleted), and the feature and runtime refusals of a dev bundle; a
  /// [StateError] in a build without devtools (`DEV-050`).
  static Future<PluxKeptDevApp?> openKeptDevApp({
    required List<PluxPublicKey> devRootKeys,
  }) async {
    if (!kPluxDevtools) {
      throw StateError('the dev channel is not part of this build');
    }
    return _rt.openKeptDevApp(devRootKeys: devRootKeys);
  }

  /// The apps whose dev bundles this device keeps (`DEV-004`), by name, as
  /// their kept sets describe themselves; under [storageDirectory], the
  /// runtime's (`PluxConfig.storageDirectory`), or the platform's. Nothing
  /// here is verified: [openKeptDevApp] verifies. Empty in a build without
  /// devtools.
  static Future<List<PluxKeptDevApp>> keptDevApps({
    String? storageDirectory,
  }) async {
    if (!kPluxDevtools) return const [];
    return keptDevAppsIn(storageDirectory ?? await platformStorageDirectory());
  }

  /// Deletes what this device keeps for the app [appId], or for every app
  /// when it is null: its kept dev bundles, the keys that seal them and the
  /// app's local stores (ADR-0118). The Plux Dev app calls it when the phone
  /// signs out, its sign-in is revoked or it is connected again, and for an
  /// app the phone may no longer open. [secrets] is the secret store of the
  /// keys, the platform's by default. Throws a [StateError] while the
  /// runtime runs an app it would delete: stop it first.
  static Future<void> forgetDevApps({
    String? appId,
    String? storageDirectory,
    SecretStore? secrets,
  }) async {
    if (!kPluxDevtools) return;
    final running = _runtime?.config.appId;
    if (running != null && (appId == null || appId == running)) {
      throw StateError('stop the runtime before forgetting its app');
    }
    await forgetDevAppsIn(
      storageDirectory ?? await platformStorageDirectory(),
      secrets ?? const PlatformSecretStore(),
      appId: appId,
    );
  }

  /// Stops the runtime: the sync isolate ends, mappings are released, and
  /// the container is disposed if Plux created it. A host that shares its
  /// container with Plux calls this before disposing it.
  static Future<void> dispose() async {
    final rt = _runtime;
    _runtime = null;
    final c = _container;
    _container = null;
    // The app's and the plugins' triggers stop before their container.
    rt?.disconnect();
    // A container Plux created is disposed (a no-op when the host disposed
    // its parent first); a shared one is left without the runtime.
    if (c != null) {
      if (_ownsContainer) {
        c.dispose();
      } else {
        c.read(pluxRuntimeProvider.notifier).set(null);
      }
    }
    await rt?.dispose();
  }
}

/// Makes Plux's container available below it, unless an enclosing scope
/// already provides it (ADR-0008). `Plux.open` wraps its pages in one;
/// host apps that do not use Riverpod wrap their app, or each `PluxView`.
final class PluxScope extends StatelessWidget {
  /// Creates a scope.
  const PluxScope({super.key, required this.child});

  /// The subtree.
  final Widget child;

  @override
  Widget build(BuildContext context) {
    final container = Plux.container;
    ProviderContainer? enclosing;
    try {
      enclosing = ProviderScope.containerOf(context, listen: false);
    } on StateError {
      enclosing = null;
    }
    final scoped = identical(enclosing, container)
        ? child
        : UncontrolledProviderScope(container: container, child: child);
    final rt = container.read(pluxRuntimeProvider);
    if (!kPluxDevtools || rt == null) return scoped;
    return DevPreviewScope(overrides: rt.devPreview, child: scoped);
  }
}

/// A ready-made settings tile for manual sync (SYN-002): the active
/// release, the last sync's outcome, and a button that syncs now.
final class PluxSyncTile extends ConsumerWidget {
  /// Creates the tile.
  const PluxSyncTile({super.key, this.title = 'Content updates'});

  /// The tile's title.
  final String title;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final release = ref.watch(activeReleaseProvider);
    final event = ref.watch(syncStatusProvider);
    final busy = event is SyncChecking || event is SyncDownloading;
    final subtitle = switch (event) {
      SyncChecking() => 'Checking…',
      SyncDownloading(:final progress) =>
        'Downloading ${(progress * 100).round()}%',
      SyncStaged(:final sequence) => 'Release $sequence ready',
      SyncActivated(:final sequence) ||
      SyncUpToDate(
        sequence: final int sequence,
      ) => 'Up to date (release $sequence)',
      SyncFailed(:final error) => 'Update failed (${error.code.id})',
      SyncRolledBack(:final to) => 'Restored release $to',
      _ => release == null ? 'No content yet' : 'Release ${release.sequence}',
    };
    return ListTile(
      title: Text(title),
      subtitle: Text(subtitle),
      trailing: busy
          ? const SizedBox.square(
              dimension: 24,
              child: CircularProgressIndicator(strokeWidth: 2),
            )
          : IconButton(
              tooltip: 'Check for updates',
              icon: const Icon(Icons.refresh),
              onPressed: () => unawaited(Plux.sync()),
            ),
      onTap: busy ? null : () => unawaited(Plux.sync()),
    );
  }
}
