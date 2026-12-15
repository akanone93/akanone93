// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// The Plux Dev app (DEV-001, DEV-002, ADR-0104): connect the phone once,
/// see your apps, tap one and it opens at its entry screen, joined to your
/// Studio session and live: every edit arrives as you make it. What Studio
/// sent last stays on the phone, per app, and opens without Studio (DEV-004,
/// ADR-0118) until the phone signs out.
library;

import 'dart:async';

import 'package:flutter/foundation.dart' show ValueListenable, kDebugMode;
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:go_router/go_router.dart';
import 'package:plux_dev/dev_http.dart';
import 'package:plux_dev/development_roots.dart';
import 'package:plux_dev/optional_packages.dart';
import 'package:plux_dev/src/apps_screen.dart';
import 'package:plux_dev/src/connect_screen.dart';
import 'package:plux_dev/src/dev_tooling.dart';
import 'package:plux_dev/src/pairing_scanner.dart';
import 'package:plux_dev/src/phone.dart';
import 'package:plux_dev/src/run_screen.dart';
import 'package:plux_dev/src/stand_in.dart';
import 'package:plux_dev/src/ui/number_picker.dart';
import 'package:plux_dev/src/ui/theme.dart';
import 'package:plux_devtools/plux_devtools.dart'
    show PluxDevError, PluxDevSession;
import 'package:plux_flutter/plux_flutter.dart';
import 'package:plux_go_router/plux_go_router.dart';

/// Starts the runtime with [config]; `Plux.initialize` unless a test
/// replaces it.
typedef RuntimeStarter = Future<Object?> Function(PluxConfig config);

/// Stops the runtime; `Plux.dispose` unless a test replaces it.
typedef RuntimeStopper = Future<void> Function();

/// Gives the running app the runtime's providers; `PluxScope` unless a test
/// replaces it (the scope needs a started runtime).
typedef RuntimeScope = Widget Function(Widget child);

/// The entry route of the running app; `Plux.entryRoute` unless a test
/// replaces it.
typedef EntryRouteOf = ValueListenable<String?> Function();

Widget _pluxScope(Widget child) => PluxScope(child: child);

ValueListenable<String?> _pluxEntryRoute() => Plux.entryRoute;

/// Lists the apps the phone keeps; `Plux.keptDevApps` unless a test
/// replaces it.
typedef KeptApps = Future<List<PluxKeptDevApp>> Function();

/// Opens the running app's kept dev bundles, verified under [keys];
/// `Plux.openKeptDevApp` unless a test replaces it.
typedef KeptOpener = Future<PluxKeptDevApp?> Function(List<PluxPublicKey> keys);

/// Deletes what the phone keeps for [appId], or for every app;
/// `Plux.forgetDevApps` unless a test replaces it.
typedef KeptForgetter = Future<void> Function({String? appId});

Future<List<PluxKeptDevApp>> _pluxKeptApps() => Plux.keptDevApps();

Future<PluxKeptDevApp?> _pluxOpenKept(List<PluxPublicKey> keys) =>
    Plux.openKeptDevApp(devRootKeys: keys);

Future<void> _pluxForget({String? appId}) => Plux.forgetDevApps(appId: appId);

/// The words for a session that refused the phone with the error [code]
/// when it paired (build log row 380): a device check that could not be
/// made says what to do, never a Dart error's text.
String sessionRefusal(String code) => switch (code) {
  'PLX-6009' =>
    "This phone's device check could not be completed ($code). Try again in a moment; if it keeps failing, sign this phone out (… › Sign out) and connect it again.",
  'PLX-6010' => proofRefusedText,
  _ => 'The session refused this phone ($code).',
};

/// The words for a kept version of [app] that did not open: it no longer
/// verifies under the key the phone trusts for it, or the phone trusts none
/// (ADR-0118); it is deleted.
String keptFailure(String app) =>
    '$app could not open its kept version: this phone no longer trusts it, so it was deleted. Open $app in Studio and tap it here again.';

/// What the sheet says of a kept app that runs without Studio.
String keptNotice(PluxKeptDevApp kept) =>
    'Not live: this is what Studio sent last, updated ${keptWhen(kept.updatedAt)}. Edits reach it once it joins Studio again (Join again).';

/// The words for a failed join of [app].
String joinFailure(Object error, String app) => switch (error) {
  DevPhoneException(failure: DevPhoneFailure.noLiveSession) =>
    'Open $app in Studio first (any of its plugins), then tap it here again.',
  DevPhoneException(failure: DevPhoneFailure.wrongNumber) =>
    "That wasn't the number Studio showed. In Studio, choose Let it try again, then tap $app again.",
  DevPhoneException(failure: DevPhoneFailure.closed) =>
    'The request expired before a number was picked. Tap $app to try again.',
  DevPhoneException(failure: DevPhoneFailure.unreachable) => "Studio's server can't be reached. Check the phone's connection (adb reverse for a USB phone).",
  DevPhoneException(failure: DevPhoneFailure.rateLimited) =>
    'Too many attempts. Wait a few minutes and try again.',
  DevPhoneException(failure: DevPhoneFailure.proofRefused) => proofRefusedText,
  DevPhoneException(failure: DevPhoneFailure.reconnect) => 'Connect this phone again from Studio (Profile › Phones) so that it trusts your organisation\'s apps.',
  DevPhoneException(failure: DevPhoneFailure.untrusted, :final message) =>
    "$app was not opened: its key isn't certified by your organisation's development root ($message).",
  DevPhoneException(:final message) => '$app could not join: $message',
  _ => '$app could not start: $error',
};

/// The Dev app.
final class DevApp extends StatefulWidget {
  /// Creates the app. It holds no key of its own: the phone pins its
  /// organisation's development root when it is connected, and each app
  /// opens with the development key that root certifies for it (ADR-0109).
  /// [phones] gives the phone's sign-in;
  /// [startRuntime], [stopRuntime], [scope], [entryRoute] and [scan]
  /// replace the runtime and the camera in tests.
  const DevApp({
    super.key,
    required this.phones,
    this.deviceName = '',
    this.startRuntime = Plux.initialize,
    this.stopRuntime = Plux.dispose,
    this.scope = _pluxScope,
    this.entryRoute = _pluxEntryRoute,
    this.scan,
    this.newSession,
    this.diagnostics,
    this.keptApps = _pluxKeptApps,
    this.openKept = _pluxOpenKept,
    this.forgetApps = _pluxForget,
    this.setAuthDelegate = Plux.setAuthDelegate,
    this.debugBuild = kDebugMode,
  });

  /// Sets the running app's auth delegate, for the dev session's stand-in
  /// user (DEV-005, ADR-0121); the runtime's unless a test replaces it.
  final void Function(PluxAuthDelegate? delegate) setAuthDelegate;

  /// Whether this is a debug build: only a debug build offers the stand-in
  /// user (DEV-005).
  final bool debugBuild;

  /// Lists the apps the phone keeps (DEV-004).
  final KeptApps keptApps;

  /// Opens the running app's kept dev bundles.
  final KeptOpener openKept;

  /// Deletes what the phone keeps.
  final KeptForgetter forgetApps;

  /// Makes the dev session of a running app; the runtime's unless a test
  /// replaces it.
  final PluxDevSession Function()? newSession;

  /// The running app's diagnostics for the dev sheet; the runtime's unless a
  /// test replaces them.
  final PluxDiagnostics? Function()? diagnostics;

  /// The phone's sign-in.
  final PhoneDirectory phones;

  /// The phone's name in the session's device list.
  final String deviceName;

  /// Starts the runtime.
  final RuntimeStarter startRuntime;

  /// Stops the runtime.
  final RuntimeStopper stopRuntime;

  /// Provides the runtime to the app once it runs.
  final RuntimeScope scope;

  /// The running app's entry route.
  final EntryRouteOf entryRoute;

  /// Scans a code; the camera unless a test replaces it.
  final Future<String?> Function(NavigatorState navigator)? scan;

  @override
  State<DevApp> createState() => _DevAppState();
}

/// How often a phone whose session ended tries to join Studio again while
/// it waits, as when Studio was closed and is opened again.
const Duration rejoinInterval = Duration(seconds: 15);

/// A running app: its router, its dev tools and how it follows its link.
final class _Running {
  _Running(
    this.name,
    this.appId,
    this.environment,
    this.router,
    this.tooling,
    this.standIn,
  );

  final String name;
  final String appId;
  final String environment;
  final GoRouter router;
  final DevTooling tooling;

  /// The dev session's stand-in signed-in user (DEV-005); it ends with the
  /// session and when the app is left.
  final DevStandIn standIn;

  /// What the phone is doing about its link, for the dev sheet.
  final ValueNotifier<String?> notice = ValueNotifier(null);

  /// Whether the number picker of a rejoin is up: it opens on the app's
  /// navigator, under the debug panel, so the panel steps aside meanwhile.
  final ValueNotifier<bool> picking = ValueNotifier(false);

  /// Whether a join is under way.
  bool joining = false;

  /// The first pairing, while it runs beside the kept version (ADR-0119);
  /// leaving waits for it, so that the session it makes ends with the app.
  Future<void>? pairing;

  /// Whether the person turned the number down: the phone waits for them to
  /// ask again rather than asking on its own.
  bool declined = false;

  /// Tries to join again while the session is over and Studio is not open.
  Timer? retry;

  /// The link's state when last seen, to notice it ending.
  DevLinkState? last;

  void Function()? stopFollowing;

  void dispose() {
    retry?.cancel();
    stopFollowing?.call();
    standIn.dispose();
    notice.dispose();
    picking.dispose();
  }
}

final class _DevAppState extends State<DevApp> {
  final GlobalKey<NavigatorState> _launcher = GlobalKey();
  final GlobalKey<ScaffoldMessengerState> _messenger = GlobalKey();
  bool _restoring = true;
  SignedInPhone? _phone;
  String? _signedOutNotice;
  List<DevPhoneApp> _apps = const [];
  _Running? _running;

  /// The apps the phone keeps, as last listed (ADR-0118).
  Map<String, PluxKeptDevApp> _kept = const {};

  /// The runtime of the app last left, stopping; nothing kept is deleted
  /// while it runs.
  Future<void>? _stopping;

  /// Deletions of kept apps, in order; a list read waits for them.
  Future<void> _wiping = Future<void>.value();

  /// Takes back for the open Dev panel; made before any app below exists.
  final DevBackGate _backGate = DevBackGate();

  @override
  void initState() {
    super.initState();
    unawaited(_restore());
  }

  @override
  void dispose() {
    _backGate.dispose();
    final running = _running;
    if (running != null) {
      running.dispose();
      running.router.dispose();
      unawaited(running.tooling.dispose());
    }
    super.dispose();
  }

  Future<void> _restore() async {
    SignedInPhone? phone;
    try {
      phone = await widget.phones.restore();
    } on Object {
      phone = null;
    }
    if (mounted) {
      setState(() {
        _phone = phone;
        _restoring = false;
      });
    }
  }

  Future<String?> _scan() async {
    final navigator = _launcher.currentState;
    if (navigator == null) return null;
    return (widget.scan ?? scanPairingCode)(navigator);
  }

  void _say(String message) => _messenger.currentState
    ?..hideCurrentSnackBar()
    ..showSnackBar(SnackBar(content: Text(message)));

  Future<List<DevPhoneApp>> _loadApps() async {
    final phone = _phone;
    if (phone == null) return const [];
    try {
      final apps = await phone.apps();
      _apps = apps;
      // An app the person may no longer open keeps nothing here (ADR-0118).
      final listed = {for (final a in apps) a.id};
      for (final k in await _keptApps()) {
        if (!listed.contains(k.appId)) await _forget(appId: k.appId);
      }
      return apps;
    } on DevPhoneException catch (e) {
      if (e.failure == DevPhoneFailure.signedOut) _signedOut();
      rethrow;
    }
  }

  /// The apps the phone keeps, once pending deletions are done; none when
  /// they cannot be read.
  Future<List<PluxKeptDevApp>> _keptApps() async {
    await _wiping;
    try {
      final kept = await widget.keptApps();
      _kept = {for (final k in kept) k.appId: k};
      return kept;
    } on Object {
      return const [];
    }
  }

  /// Deletes what the phone keeps for [appId], or for every app, once no
  /// runtime runs (ADR-0118).
  Future<void> _forget({String? appId}) {
    final next = _wiping.then((_) async {
      await _stopping;
      try {
        await widget.forgetApps(appId: appId);
      } on Object {
        // Nothing kept, or no storage: nothing to delete.
      }
      _kept = appId == null
          ? const {}
          : {
              for (final e in _kept.entries)
                if (e.key != appId) e.key: e.value,
            };
    });
    _wiping = next;
    return next;
  }

  /// The server says the phone's sign-in is revoked or lapsed: everything
  /// kept goes with it.
  void _signedOut() {
    unawaited(_forget());
    if (!mounted) return;
    setState(() {
      _phone = null;
      _signedOutNotice =
          'This phone was signed out. Connect it again from Studio.';
    });
  }

  Future<void> _signOut() async {
    await _phone?.signOut();
    await _forget();
    if (mounted) setState(() => _phone = null);
  }

  /// Opens [app]: joins the person's Studio session of it, after the number
  /// match the first time, then starts it at its entry screen.
  Future<void> _open(DevPhoneApp app) async {
    final phone = _phone;
    final context = _launcher.currentContext;
    if (phone == null || context == null) return;
    final kept = _kept[app.id];
    // Not open in Studio: what Studio sent last, without it (ADR-0118).
    if (kept != null && !app.live) return _openKept(app.name, kept);
    try {
      final join = await phone.requestJoin(app.id);
      var picked = 0;
      if (join.needsNumber) {
        if (!context.mounted) return;
        final number = await pickNumber(
          context,
          options: join.options,
          title: 'Pick the number shown in Studio',
          detail: 'Joining ${app.name} on this phone',
          expiresAt: join.expiresAt,
        );
        if (number == null) {
          // A cancel needs no words; a sheet that closed because the request
          // ran out does, as the server's own refusal of a late pick has
          // (build log row 355).
          final at = join.expiresAt;
          if (at != null && !DateTime.now().isBefore(at)) {
            _say(
              joinFailure(
                const DevPhoneException(DevPhoneFailure.closed, 'expired'),
                app.name,
              ),
            );
          }
          return;
        }
        picked = number;
      }
      // The pairing and the app's development key, checked against the
      // organisation's root: the only key the app's dev bundles verify under.
      final joined = await phone.completeJoin(join, picked);
      await _launch(app.name, app.id, join.environment, joined.pairingLink, [
        joined.developmentKey,
      ]);
    } on DevPhoneException catch (e) {
      if (e.failure == DevPhoneFailure.signedOut) {
        _signedOut();
      } else if (kept != null &&
          (e.failure == DevPhoneFailure.noLiveSession ||
              e.failure == DevPhoneFailure.unreachable)) {
        await _openKept(app.name, kept);
      } else {
        _say(joinFailure(e, app.name));
      }
    }
  }

  /// Opens the kept app [kept] without Studio, with the development key the
  /// phone trusts for it and no other (ADR-0109, ADR-0118). A phone that
  /// trusts no key for it any more forgets it.
  Future<void> _openKept(String name, PluxKeptDevApp kept) async {
    final key = await _phone?.trustedKeyOf(kept.appId);
    if (key == null) {
      await _forget(appId: kept.appId);
      _say(keptFailure(name));
      return;
    }
    await _launch(name, kept.appId, kept.environment, null, [key]);
  }

  /// Scans a code from the app list: a session's pairing code opens its app
  /// at once; a sign-in code connects the phone again.
  Future<void> _scanCode() async {
    final text = await _scan();
    if (text == null || text.trim().isEmpty) return;
    if (DevSignInLink.matches(text)) {
      setState(() => _phone = null);
      _say('Connect the phone again: scan the code once more.');
      return;
    }
    final appId = pairingAppOf(text);
    if (appId == null) {
      _say("That isn't a Plux Dev code.");
      return;
    }
    final name =
        _apps.where((a) => a.id == appId).firstOrNull?.name ?? 'The app';
    // A scanned code joins no session through the phone, so it brings no key:
    // the app opens with the key trusted when it was last opened from the
    // list, or not at all (ADR-0109).
    final key = await _phone?.trustedKeyOf(appId);
    if (key == null) {
      _say('Open $name from the list once, so this phone trusts its key.');
      return;
    }
    await _launch(name, appId, devEnvironment, text, [key]);
  }

  /// Starts the runtime for [appId] in [environment], trusting [keys]
  /// alone, the app's certified development key, opens what the phone keeps
  /// of it at once and pairs it with [link], running the kept version
  /// meanwhile (ADR-0119); without a link it runs as kept, not live
  /// (ADR-0118). The app then opens at its entry screen.
  Future<void> _launch(
    String name,
    String appId,
    String environment,
    String? link,
    List<PluxPublicKey> keys,
  ) async {
    // The app left last stops first: it may still wait for its pairing, and
    // its stop must not stop this app's runtime.
    await _stopping;
    final phone = _phone;
    if (phone == null || !mounted) return;
    final key = GlobalKey<NavigatorState>();
    final tooling = DevTooling(
      rootKeys: keys,
      navigatorKey: key,
      deviceName: widget.deviceName,
      scan: widget.scan,
      session: widget.newSession?.call(),
      diagnostics: widget.diagnostics,
      keepAs: name,
    );
    final router = GoRouter(
      navigatorKey: key,
      routes: [
        GoRoute(
          path: '/',
          builder: (context, _) => DevLaunchScreen(
            appName: name,
            entryRoute: widget.entryRoute(),
            refused: tooling.session.refused,
            // A kept app's release decides, as outside a session.
            applied: link == null ? null : tooling.session.applied,
            onLeave: _leave,
          ),
        ),
        // An app shell, its tab bar and one stack per tab (row 383).
        GoRoute(
          path: '$shellPrefix/:shell',
          builder: (context, state) => PluxScope(
            child: PluxShell(
              state.pathParameters['shell']!,
              initialTab: state.uri.queryParameters['tab'],
            ),
          ),
        ),
        ...PluxGoRoutes().routes,
      ],
    );
    final packages = DevPackages(router: router);
    tooling.attachSecurity(packages.security);
    PluxKeptDevApp? opened;
    String? notice;
    try {
      await widget.startRuntime(
        packages.configFor(
          appId: appId,
          endpoint: phone.account.server,
          environment: environment.isEmpty ? devEnvironment : environment,
          rootKeys: keys,
          hostBuild: devHostBuild,
          // Top-level functions: the runtime calls them on its sync and data
          // isolates too, and a closure over this state cannot be sent there
          // ("object is unsendable"). The network profiles of the dev tools
          // (DevNetworkSimulation) therefore do not reach these requests.
          client: devHttpClient,
          webSocketClient: devIoClient,
        ),
      );
      // What the last session sent shows at once, verified again; a
      // session's first dev bundle replaces it (ADR-0118).
      try {
        opened = await widget.openKept(keys);
      } on Object {
        opened = null;
      }
      if (link == null) {
        if (opened == null) {
          router.dispose();
          await tooling.dispose();
          await _stopQuietly();
          await _forget(appId: appId);
          _say(keptFailure(name));
          return;
        }
        notice = keptNotice(opened);
      } else if (opened == null) {
        // Nothing kept to run meanwhile: the app opens once it is paired.
        await tooling.session.pair(link);
        if (tooling.session.state.value case PluxDevError(:final code)) {
          router.dispose();
          await tooling.dispose();
          await _stopQuietly();
          _say('$name could not start. ${sessionRefusal(code)}');
          return;
        }
      }
    } on Object catch (e) {
      router.dispose();
      await tooling.dispose();
      await _stopQuietly();
      _say('$name could not start: $e');
      return;
    }
    if (!mounted) return;
    final running = _Running(
      name,
      appId,
      environment,
      router,
      tooling,
      DevStandIn(
        session: tooling.session,
        setAuthDelegate: widget.setAuthDelegate,
        debugBuild: widget.debugBuild,
      ),
    );
    running.notice.value = notice;
    _follow(running);
    setState(() => _running = running);
    // The kept version runs while the pairing is made, instead of after it
    // (ADR-0119): the pairing's round trips no longer stand before the app.
    if (link != null && opened != null) {
      running.pairing = _pairKept(running, link, opened);
    }
  }

  /// Pairs [running], which runs its kept version [kept] meanwhile, with
  /// [link]. A refusal leaves the kept version running and says why, as a
  /// refused pairing before it did; a rejoin waits until this one is over.
  Future<void> _pairKept(
    _Running running,
    String link,
    PluxKeptDevApp kept,
  ) async {
    final session = running.tooling.session;
    running.joining = true;
    running.notice.value = 'Joining Studio…';
    try {
      await session.pair(link);
    } finally {
      running.joining = false;
    }
    if (_running != running) return;
    running.notice.value = switch (session.state.value) {
      PluxDevError(:final code) =>
        '${sessionRefusal(code)} ${keptNotice(kept)}',
      _ => null,
    };
  }

  /// Joins Studio again on its own when the session ends (Studio closed or
  /// reloaded into a new session, the session expired): at once, then every
  /// [rejoinInterval] while Studio is not open, and when the app comes back
  /// to the foreground.
  void _follow(_Running running) {
    final link = running.tooling.session.link;
    void changed() {
      final now = link.value;
      if (now == DevLinkState.ended && running.last != DevLinkState.ended) {
        unawaited(_rejoin(running, asked: false));
      }
      if (now == DevLinkState.live) {
        running.retry?.cancel();
        running.notice.value = null;
        running.declined = false;
      }
      running.last = now;
    }

    link.addListener(changed);
    final lifecycle = AppLifecycleListener(
      onResume: () {
        if (link.value == DevLinkState.ended) {
          unawaited(_rejoin(running, asked: false));
        }
      },
    );
    running.stopFollowing = () {
      link.removeListener(changed);
      lifecycle.dispose();
    };
  }

  /// Connects the running app again (ADR-0104). A socket that is retrying
  /// tries at once; a session that is over is joined again — with the number
  /// match when Studio's session is a new one, the picker showing by itself.
  /// [asked] is true when the person asked, so a failure is said and a
  /// turned-down number is asked again.
  Future<void> _rejoin(_Running running, {required bool asked}) async {
    final phone = _phone;
    final session = running.tooling.session;
    final link = session.link.value;
    if (phone == null || running.joining || _running != running) return;
    if (link == DevLinkState.reconnecting || link == DevLinkState.connecting) {
      session.reconnectNow();
      return;
    }
    if (link == DevLinkState.live) return;
    if (running.declined && !asked) return;
    running.joining = true;
    running.retry?.cancel();
    running.notice.value = 'Joining Studio again…';
    try {
      final join = await phone.requestJoin(running.appId);
      var pairing = join.pairingLink;
      if (pairing == null) {
        final context = running.tooling.navigatorKey.currentContext;
        if (context == null || !context.mounted) return;
        running.notice.value = 'Pick the number Studio shows to join again.';
        running.picking.value = true;
        final int? picked;
        try {
          picked = await pickNumber(
            context,
            options: join.options,
            title: 'Pick the number shown in Studio',
            detail: 'Joining ${running.name} again',
            expiresAt: join.expiresAt,
          );
        } finally {
          if (_running == running) running.picking.value = false;
        }
        if (picked == null) {
          running.declined = true;
          running.notice.value =
              'Not connected. Tap Join again when you want to connect.';
          return;
        }
        pairing = (await phone.completeJoin(join, picked)).pairingLink;
      }
      if (_running != running) return;
      // The ended pairing goes; the runtime keeps running and takes the
      // session's draft again from the new one.
      await session.end();
      await session.pair(pairing);
      if (session.state.value case PluxDevError(:final code)) {
        throw DevPhoneException(DevPhoneFailure.other, sessionRefusal(code));
      }
      running.declined = false;
      running.notice.value = null;
    } on DevPhoneException catch (e) {
      if (e.failure == DevPhoneFailure.signedOut) {
        _leave();
        _signedOut();
        return;
      }
      running.notice.value = e.failure == DevPhoneFailure.noLiveSession
          ? 'Open ${running.name} in Studio; this phone joins again by itself.'
          : joinFailure(e, running.name);
      if (asked && e.failure != DevPhoneFailure.noLiveSession) {
        _say(joinFailure(e, running.name));
      }
      if (e.failure == DevPhoneFailure.noLiveSession ||
          e.failure == DevPhoneFailure.unreachable) {
        running.retry = Timer(
          rejoinInterval,
          () => unawaited(_rejoin(running, asked: false)),
        );
      }
    } finally {
      running.joining = false;
    }
  }

  Future<void> _stopQuietly() async {
    try {
      await widget.stopRuntime();
    } on Object {
      // Nothing was started.
    }
  }

  /// Leaves the running app: the pairing ends, the runtime stops, the list
  /// shows again.
  void _leave() {
    final running = _running;
    if (running == null) return;
    setState(() => _running = null);
    running.dispose();
    final stopping = () async {
      // A first pairing still under way ends with the app, once it is made.
      final pairing = running.pairing;
      if (pairing != null) await pairing;
      await running.tooling.session.end();
      await running.tooling.dispose();
      running.router.dispose();
      await _stopQuietly();
    }();
    _stopping = stopping;
    unawaited(stopping);
  }

  @override
  Widget build(BuildContext context) {
    final running = _running;
    if (running != null) {
      return widget.scope(
        MaterialApp.router(
          title: running.name,
          debugShowCheckedModeBanner: false,
          routerConfig: running.router,
          theme: devTheme(systemBars: false),
          builder: (context, child) => DevRunOverlay(
            tooling: running.tooling,
            appName: running.name,
            standIn: running.standIn,
            onLeave: _leave,
            onReconnect: () => unawaited(_rejoin(running, asked: true)),
            notice: running.notice,
            picking: running.picking,
            backGate: _backGate,
            child: running.tooling.wrap(child!),
          ),
        ),
      );
    }
    final phone = _phone;
    return MaterialApp(
      title: 'Plux Dev',
      debugShowCheckedModeBanner: false,
      navigatorKey: _launcher,
      scaffoldMessengerKey: _messenger,
      theme: devTheme(),
      // Readable status-bar icons on every screen of the launcher, bar or not.
      builder: (context, child) => AnnotatedRegion<SystemUiOverlayStyle>(
        value: devSystemBars,
        child: child!,
      ),
      home: _restoring
          ? const Scaffold(body: Center(child: CircularProgressIndicator()))
          : phone == null
          ? _Connect(
              notice: _signedOutNotice,
              child: ConnectScreen(
                scan: (_) => _scan(),
                claim: widget.phones.claim,
                onSignedIn: (p) {
                  // Connecting again pins a new root and forgets the keys
                  // the phone trusted: nothing kept opens under it
                  // (ADR-0109, ADR-0118).
                  unawaited(_forget());
                  setState(() {
                    _phone = p;
                    _signedOutNotice = null;
                  });
                },
              ),
            )
          : AppsScreen(
              key: ValueKey(phone.account.phoneId),
              account: phone.account,
              load: _loadApps,
              onOpen: _open,
              onScan: _scanCode,
              onSignOut: _signOut,
              kept: _keptApps,
            ),
    );
  }
}

/// The connect screen, with the notice of a phone that was signed out.
final class _Connect extends StatelessWidget {
  const _Connect({required this.notice, required this.child});

  final String? notice;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    final n = notice;
    if (n == null) return child;
    return Stack(
      children: [
        child,
        Positioned(
          left: 16,
          right: 16,
          bottom: 16 + MediaQuery.paddingOf(context).bottom,
          child: DevCard(child: Text(n)),
        ),
      ],
    );
  }
}
