// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// An app as it runs in the Dev app (DEV-001, ADR-0104): straight to its
/// entry screen, then its own routes, with one floating button that says
/// whether the phone is live with Studio and holds the dev actions.
library;

import 'dart:async';

import 'package:flutter/foundation.dart' show ValueListenable;
import 'package:flutter/gestures.dart' show DragStartBehavior;
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:go_router/go_router.dart';
import 'package:plux_dev/src/dev_tooling.dart';
import 'package:plux_dev/src/stand_in.dart';
import 'package:plux_dev/src/ui/dev_sheet.dart';
import 'package:plux_dev/src/ui/status_pill.dart';
import 'package:plux_dev/src/ui/theme.dart';
import 'package:plux_flutter/plux_flutter.dart';
import 'package:plux_go_router/plux_go_router.dart';

/// How long the launch screen waits for the release to name the entry
/// screen before it says the app has none.
const Duration entryWait = Duration(seconds: 20);

/// The location of the entry screen [route] in the Dev app's router.
String entryLocation(String route, {({String shell, String tab})? inShell}) =>
    inShell == null
    ? '${PluxGoRoutes.prefix}/$route'
    : '$shellPrefix/${inShell.shell}?tab=${inShell.tab}';

/// The location of an app shell (NAV-005): `/plux-shell/<shell>?tab=<tab>`,
/// its tab bar with one stack per tab (build log row 383).
const String shellPrefix = '/plux-shell';

/// The first route of a running app: it opens the entry screen as soon as
/// the release names it, the dev bundle Studio sends on joining included.
/// A dev bundle the phone refused is said at once, with its reason, rather
/// than waited for: the screen it would have opened is not coming.
final class DevLaunchScreen extends StatefulWidget {
  /// Creates the screen.
  const DevLaunchScreen({
    super.key,
    required this.appName,
    required this.entryRoute,
    required this.onLeave,
    this.refused,
    this.applied,
    this.shellOf = Plux.shellTabOf,
  });

  /// The shell and tab that start at a route, or null (`Plux.shellTabOf`):
  /// an entry route a shell tab starts at opens in that shell, with the
  /// app's tab bar, so its `switchTab` steps have a shell (row 383).
  final ({String shell, String tab})? Function(String route) shellOf;

  /// The app's name.
  final String appName;

  /// The app's entry route, as the release names it (`Plux.entryRoute`).
  final ValueListenable<String?> entryRoute;

  /// Why the last dev bundle was refused, or null.
  final ValueListenable<PluxException?>? refused;

  /// How many dev bundles arrived and were not refused; while none has, a
  /// long wait means Studio sent nothing yet, not that the app has no entry
  /// screen (#247). Null outside a dev session: the release decides.
  final ValueListenable<int>? applied;

  /// Leaves the app.
  final VoidCallback onLeave;

  @override
  State<DevLaunchScreen> createState() => _DevLaunchScreenState();
}

final class _DevLaunchScreenState extends State<DevLaunchScreen> {
  Timer? _timer;
  bool _waitedLong = false;

  @override
  void initState() {
    super.initState();
    widget.entryRoute.addListener(_go);
    _timer = Timer(entryWait, () {
      if (mounted) setState(() => _waitedLong = true);
    });
    WidgetsBinding.instance.addPostFrameCallback((_) => _go());
  }

  @override
  void dispose() {
    _timer?.cancel();
    widget.entryRoute.removeListener(_go);
    super.dispose();
  }

  void _go() {
    final route = widget.entryRoute.value;
    if (route == null || !mounted) return;
    context.go(entryLocation(route, inShell: widget.shellOf(route)));
  }

  @override
  Widget build(BuildContext context) => ValueListenableBuilder<PluxException?>(
    valueListenable: widget.refused ?? _noRefusal,
    builder: (context, refused, _) => ValueListenableBuilder<int>(
      valueListenable: widget.applied ?? _oneApplied,
      builder: (context, applied, _) => _page(context, refused, applied > 0),
    ),
  );

  Widget _page(BuildContext context, PluxException? refused, bool arrived) {
    final text = Theme.of(context).textTheme;
    return Scaffold(
      body: SafeArea(
        child: Center(
          child: Padding(
            padding: const EdgeInsets.all(DevSizes.page),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                if (refused != null) ...[
                  Text(
                    '${widget.appName} could not open',
                    style: text.titleLarge,
                    textAlign: TextAlign.center,
                  ),
                  const SizedBox(height: 8),
                  Text(
                    refusalAdvice(refused),
                    style: text.bodyMedium,
                    textAlign: TextAlign.center,
                  ),
                  const SizedBox(height: 8),
                  SelectableText(
                    '${refused.code.id}: ${refused.message}',
                    key: const Key('dev-refusal'),
                    style: text.bodySmall,
                    textAlign: TextAlign.center,
                  ),
                  const SizedBox(height: 24),
                  OutlinedButton(
                    onPressed: widget.onLeave,
                    child: const Text('Back to apps'),
                  ),
                ] else if (!_waitedLong) ...[
                  const CircularProgressIndicator(),
                  const SizedBox(height: 24),
                  Text('Opening ${widget.appName}…', style: text.titleLarge),
                ] else if (!arrived) ...[
                  const CircularProgressIndicator(),
                  const SizedBox(height: 24),
                  Text(
                    'Studio has not sent ${widget.appName} yet',
                    key: const Key('dev-nothing-sent'),
                    style: text.titleLarge,
                    textAlign: TextAlign.center,
                  ),
                  const SizedBox(height: 8),
                  Text(
                    'Keep the app open in Studio: it sends the app as soon as its draft compiles. If a draft does not compile, Studio says why in its console.',
                    style: text.bodyMedium,
                    textAlign: TextAlign.center,
                  ),
                  const SizedBox(height: 24),
                  OutlinedButton(
                    onPressed: widget.onLeave,
                    child: const Text('Back to apps'),
                  ),
                ] else ...[
                  Text(
                    '${widget.appName} has no entry screen yet',
                    style: text.titleLarge,
                    textAlign: TextAlign.center,
                  ),
                  const SizedBox(height: 8),
                  Text(
                    'Choose the entry screen in Studio, in the app canvas. It opens here as soon as it is set.',
                    style: text.bodyMedium,
                    textAlign: TextAlign.center,
                  ),
                  const SizedBox(height: 24),
                  OutlinedButton(
                    onPressed: widget.onLeave,
                    child: const Text('Back to apps'),
                  ),
                ],
              ],
            ),
          ),
        ),
      ),
    );
  }
}

/// Takes the system back for the open Dev panel, ahead of the running app.
///
/// The binding asks its observers in the order they were added, so the gate is
/// added before the running app's `WidgetsApp` exists (the state that builds
/// that app creates it in `initState`); added later, the app's navigator would
/// pop its own route first. While [handler] is set, a back (or a predictive
/// back gesture) calls it instead of reaching the app.
final class DevBackGate with WidgetsBindingObserver {
  /// Adds the gate to the binding.
  DevBackGate() {
    WidgetsBinding.instance.addObserver(this);
  }

  /// What a back does now, or null to leave back to the app.
  VoidCallback? handler;

  /// Removes the gate from the binding.
  void dispose() => WidgetsBinding.instance.removeObserver(this);

  @override
  Future<bool> didPopRoute() async {
    final handle = handler;
    if (handle == null) {
      return false;
    }
    handle();
    return true;
  }

  @override
  bool handleStartBackGesture(PredictiveBackEvent backEvent) => handler != null;

  @override
  void handleCommitBackGesture() => handler?.call();
}

/// The running app with the floating dev button above it.
///
/// The button opens the debug panel in place, over the app, as a light
/// overlay: no route is pushed on the app's navigator (the panel used to be a
/// modal bottom sheet there, which stalled on its first open and added an
/// entry to the app's own navigation). The panel is built on its first open
/// and kept afterwards, so it opens at once from then on; its handle drags it
/// taller or shorter, and dragging it low or tapping beside it closes it.
final class DevRunOverlay extends StatefulWidget {
  /// Creates the overlay over [child].
  const DevRunOverlay({
    super.key,
    required this.tooling,
    required this.appName,
    required this.onLeave,
    required this.child,
    this.onReconnect,
    this.notice,
    this.picking,
    this.backGate,
    this.standIn,
  });

  /// The dev tools of the running app.
  final DevTooling tooling;

  /// The app's name.
  final String appName;

  /// Leaves the app, back to the list.
  final VoidCallback onLeave;

  /// Connects again; by default it tries the socket again at once.
  final VoidCallback? onReconnect;

  /// What the phone is doing about its link, for the sheet.
  final ValueListenable<String?>? notice;

  /// Whether a number picker is up on the app's navigator, under the panel:
  /// the panel and its scrim step aside meanwhile and come back after.
  final ValueListenable<bool>? picking;

  /// The gate that takes back for the open panel ahead of the app's own
  /// navigator; without one the panel does not claim back.
  final DevBackGate? backGate;

  /// The dev session's stand-in signed-in user (DEV-005): the sheet turns
  /// it on and off, and a chip over the app says while it stands in.
  final DevStandIn? standIn;

  /// The app.
  final Widget child;

  @override
  State<DevRunOverlay> createState() => _DevRunOverlayState();
}

final class _DevRunOverlayState extends State<DevRunOverlay> {
  /// The panel's share of the screen's height, and its limits.
  static const double _initial = 0.6;
  static const double _min = 0.35;
  static const double _max = 0.92;

  bool _open = false;
  bool _built = false;
  double _height = _initial;
  final ScrollController _scroll = ScrollController();

  /// Held on the app's top route while the panel is open, so the route does
  /// not take a predictive back gesture for itself (its `canPop` is false).
  _PanelPopEntry? _entry;
  ModalRoute<Object?>? _entryRoute;

  /// The runtime's diagnostics this overlay watches for a native screen or
  /// action the Dev app cannot run, the last entry seen, the notice shown
  /// for one and its timer (build log row 416). The runtime's diagnostics
  /// exist once it runs, so they are looked for until found.
  PluxDiagnostics? _watched;
  PluxDiagnostic? _lastSeen;
  String? _nativeNotice;
  Timer? _noticeTimer;
  Timer? _findDiagnostics;

  /// How long the notice stays.
  static const Duration _noticeTime = Duration(seconds: 5);

  @override
  void initState() {
    super.initState();
    if (!_watchDiagnostics()) {
      _findDiagnostics = Timer.periodic(const Duration(milliseconds: 500), (
        timer,
      ) {
        if (_watchDiagnostics()) timer.cancel();
      });
    }
  }

  @override
  void dispose() {
    if (_open) {
      widget.backGate?.handler = null;
    }
    _releaseEntry();
    _scroll.dispose();
    _findDiagnostics?.cancel();
    _noticeTimer?.cancel();
    _watched?.log.removeListener(_onDiagnostics);
    super.dispose();
  }

  /// Starts watching the runtime's diagnostics; false while there are none.
  bool _watchDiagnostics() {
    final d = widget.tooling.diagnostics;
    if (d == null) return false;
    _watched = d;
    _lastSeen = d.log.value.lastOrNull;
    d.log.addListener(_onDiagnostics);
    return true;
  }

  /// Shows the notice for a native route or custom action among the
  /// diagnostics reported since the last look: the Dev app has no host
  /// code, so these cannot run here (next-steps, "Dev app and native
  /// items"); the step fails and only Studio's console said why.
  void _onDiagnostics() {
    final log = _watched?.log.value ?? const <PluxDiagnostic>[];
    String? notice;
    for (var i = log.length - 1; i >= 0; i--) {
      final d = log[i];
      if (identical(d, _lastSeen)) break;
      notice ??= switch (d.error.code) {
        PluxErrorCode.nativeRouteNotRegistered =>
          "This screen is native to the app: it opens in the app's own build, "
              'not in Plux Dev.',
        PluxErrorCode.nativeActionNotRegistered =>
          "This action is native to the app: it runs in the app's own build, "
              'not in Plux Dev.',
        _ => null,
      };
    }
    _lastSeen = log.lastOrNull;
    if (notice == null || !mounted) return;
    _noticeTimer?.cancel();
    _noticeTimer = Timer(_noticeTime, () {
      if (mounted) setState(() => _nativeNotice = null);
    });
    setState(() => _nativeNotice = notice);
  }

  void _holdRoute() {
    Route<Object?>? top;
    widget.tooling.navigatorKey.currentState?.popUntil((r) {
      top = r;
      return true;
    });
    if (top case final ModalRoute<Object?> route) {
      final entry = _PanelPopEntry(_hide);
      route.registerPopEntry(entry);
      _entry = entry;
      _entryRoute = route;
    }
  }

  void _releaseEntry() {
    final entry = _entry;
    if (entry != null) {
      _entryRoute?.unregisterPopEntry(entry);
      entry.canPopNotifier.dispose();
    }
    _entry = null;
    _entryRoute = null;
  }

  /// Tells the framework (and so Android, with predictive back) whether back
  /// is handled here: WidgetsApp listens for this notification above us.
  void _claimBack(bool handles) {
    final navigator = widget.tooling.navigatorKey.currentState;
    NavigationNotification(
      canHandlePop: handles || (navigator?.canPop() ?? false),
    ).dispatch(context);
  }

  void _show() => setState(() {
    if (!_open) {
      widget.backGate?.handler = _hide;
      _holdRoute();
      _claimBack(true);
    }
    _open = true;
    _built = true;
    _height = _initial;
  });

  void _hide() {
    if (_open) {
      widget.backGate?.handler = null;
      _releaseEntry();
      _claimBack(false);
    }
    setState(() => _open = false);
  }

  void _drag(DragUpdateDetails d, double screen) => setState(
    () => _height = (_height - d.delta.dy / screen).clamp(0.2, _max),
  );

  void _release() {
    if (_height < _min) {
      _hide();
    }
  }

  @override
  Widget build(BuildContext context) {
    final media = MediaQuery.of(context);
    final screen = media.size.height;
    return AnnotatedRegion<SystemUiOverlayStyle>(
      // Readable status-bar icons on a screen without a bar of its own; an
      // app bar of the running app sets its own over this.
      value: devSystemBars,
      child: Stack(
        children: [
          // The sheet is modal: while it is open a screen reader reads it,
          // not the app beneath it (A11Y-001, build log row 389).
          Positioned.fill(
            child: ExcludeSemantics(excluding: _open, child: widget.child),
          ),
          Positioned.fill(
            child: ValueListenableBuilder<bool>(
              valueListenable: widget.picking ?? _notPicking,
              builder: (context, picking, _) => Offstage(
                offstage: picking,
                child: Stack(
                  children: [
                    if (_open)
                      Positioned.fill(
                        child: Semantics(
                          label: 'Close the Dev sheet',
                          button: true,
                          child: GestureDetector(
                            key: const Key('dev-scrim'),
                            behavior: HitTestBehavior.opaque,
                            onTap: _hide,
                            child: const ColoredBox(color: Color(0x33000000)),
                          ),
                        ),
                      ),
                    if (_built)
                      AnimatedPositioned(
                        duration: const Duration(milliseconds: 180),
                        curve: Curves.easeOutCubic,
                        left: 0,
                        right: 0,
                        bottom: _open ? 0 : -screen,
                        height: screen * _height,
                        child: Offstage(
                          offstage: !_open,
                          child: TickerMode(
                            enabled: _open,
                            child: _panel(context, screen),
                          ),
                        ),
                      ),
                  ],
                ),
              ),
            ),
          ),
          if (_nativeNotice case final notice?)
            Positioned(
              left: 16,
              right: 16,
              bottom:
                  media.padding.bottom +
                  _CornerPillState._bottomBar +
                  _CornerPillState._gap +
                  _CornerPillState._pillHeight +
                  8,
              child: Semantics(
                key: const Key('native-notice'),
                liveRegion: true,
                container: true,
                child: Theme(
                  data: devTheme(systemBars: false),
                  child: Builder(
                    builder: (context) => Material(
                      color: Theme.of(context).colorScheme.inverseSurface,
                      borderRadius: BorderRadius.circular(12),
                      elevation: 4,
                      child: Padding(
                        padding: const EdgeInsets.symmetric(
                          horizontal: 16,
                          vertical: 12,
                        ),
                        child: Text(
                          notice,
                          style: TextStyle(
                            color: Theme.of(context)
                                .colorScheme
                                .onInverseSurface,
                          ),
                        ),
                      ),
                    ),
                  ),
                ),
              ),
            ),
          // While a user stands in, a chip at the top of the safe area says
          // so: the page shows because of it, not a real user (DEV-005).
          if (widget.standIn case final standIn?)
            Positioned(
              top: 0,
              left: 0,
              right: 0,
              child: SafeArea(
                child: IgnorePointer(
                  child: ValueListenableBuilder<bool>(
                    valueListenable: standIn.active,
                    builder: (context, on, _) => on
                        ? const Align(
                            alignment: Alignment.topCenter,
                            child: Padding(
                              padding: EdgeInsets.only(top: 6),
                              child: _StandInChip(),
                            ),
                          )
                        : const SizedBox.shrink(),
                  ),
                ),
              ),
            ),
          // Over everything, debug panel included, in a corner of the safe
          // area; nearly opaque and without blur (ADR-0119).
          Positioned.fill(
            child: _CornerPill(
              // The open panel covers an app's tab bar: no room for one.
              lifted: !_open,
              child: ListenableBuilder(
                listenable: Listenable.merge([
                  widget.tooling.session.link,
                  widget.tooling.session.state,
                ]),
                builder: (context, _) => StatusPill(
                  key: const Key('dev-button'),
                  state: shownLinkOf(widget.tooling.session),
                  translucent: true,
                  onTap: _open ? _hide : _show,
                ),
              ),
            ),
          ),
        ],
      ),
    );
  }

  /// The panel: the Dev app's own theme (never the running app's), an
  /// overlay of its own for what needs one, and a handle to resize it.
  Widget _panel(BuildContext context, double screen) => Theme(
    data: devTheme(systemBars: false),
    child: Overlay(
      initialEntries: [
        OverlayEntry(
          builder: (context) => Material(
            key: const Key('dev-panel'),
            elevation: 8,
            borderRadius: const BorderRadius.vertical(top: Radius.circular(20)),
            clipBehavior: Clip.antiAlias,
            child: Column(
              children: [
                GestureDetector(
                  key: const Key('dev-panel-handle'),
                  behavior: HitTestBehavior.opaque,
                  onVerticalDragUpdate: (d) => _drag(d, screen),
                  onVerticalDragEnd: (_) => _release(),
                  child: const SizedBox(
                    height: 22,
                    child: Center(
                      child: SizedBox(
                        width: 36,
                        height: 4,
                        child: DecoratedBox(
                          decoration: BoxDecoration(
                            color: Color(0x55000000),
                            borderRadius: BorderRadius.all(Radius.circular(2)),
                          ),
                        ),
                      ),
                    ),
                  ),
                ),
                Expanded(
                  child: RepaintBoundary(
                    child: Padding(
                      // The pill floats over the panel: its last rows scroll
                      // clear of it (build log row 405), and no further, since
                      // it keeps no room for a tab bar there (row 505).
                      padding: EdgeInsets.only(
                        bottom:
                            MediaQuery.paddingOf(context).bottom +
                            _CornerPillState._gap +
                            _CornerPillState._pillHeight,
                      ),
                      child: DevSheet(
                        scroll: _scroll,
                        appName: widget.appName,
                        session: widget.tooling.session,
                        standIn: widget.standIn,
                        inspect: widget.tooling.host,
                        onInspecting: _hide,
                        diagnostics: widget.tooling.diagnostics,
                        notice: widget.notice ?? _quiet,
                        onSync: widget.tooling.sync,
                        onReconnect:
                            widget.onReconnect ??
                            widget.tooling.session.reconnectNow,
                        onLeave: () {
                          _hide();
                          widget.onLeave();
                        },
                      ),
                    ),
                  ),
                ),
              ],
            ),
          ),
        ),
      ],
    ),
  );
}

/// A pop guard for the open panel: a back that reaches the route closes the
/// panel instead.
final class _PanelPopEntry extends PopEntry<Object?> {
  _PanelPopEntry(this._close);

  final VoidCallback _close;

  @override
  final ValueNotifier<bool> canPopNotifier = ValueNotifier(false);

  @override
  void onPopInvokedWithResult(bool didPop, Object? result) {
    if (!didPop) {
      _close();
    }
  }
}

/// The status pill in a corner of the safe area: the bottom end at first,
/// clear of the app bar's actions, and wherever it is dragged, the nearest
/// corner on release (build log row 367), a top one below the app bar's row
/// (row 381). It moves only while dragged.
/// Says that a stand-in user is signed in (DEV-005).
final class _StandInChip extends StatelessWidget {
  const _StandInChip();

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Material(
      key: const Key('stand-in-chip'),
      color: scheme.tertiaryContainer,
      shape: const StadiumBorder(),
      elevation: 2,
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            Icon(
              Icons.person_outline_rounded,
              size: 16,
              color: scheme.onTertiaryContainer,
            ),
            const SizedBox(width: 6),
            Text(
              'Stand-in user',
              style: TextStyle(color: scheme.onTertiaryContainer),
            ),
          ],
        ),
      ),
    );
  }
}

final class _CornerPill extends StatefulWidget {
  const _CornerPill({required this.child, this.lifted = true});

  final Widget child;

  /// Whether a bottom corner keeps room for an app's tab bar: false while
  /// the panel is open over the app.
  final bool lifted;

  @override
  State<_CornerPill> createState() => _CornerPillState();
}

final class _CornerPillState extends State<_CornerPill> {
  /// The gap between the pill and the edges of the safe area.
  static const double _gap = 12;

  /// The height of a Material 3 bottom NavigationBar, which an app shell
  /// shows (NAV-005).
  static const double _bottomBar = 80;

  /// The pill's least height (StatusPill's own minimum).
  static const double _pillHeight = 30;

  final GlobalKey _pill = GlobalKey();
  bool _top = false;
  bool _end = true;
  Offset _dragged = Offset.zero;

  bool get _rtl => Directionality.of(context) == TextDirection.rtl;

  /// Snaps to the corner nearest where the pill was let go: its place at
  /// rest, which a drag leaves alone, moved by the drag, so a release in the
  /// frame of the last move counts that move too.
  void _snap() {
    final area = context.findRenderObject()! as RenderBox;
    final rest = _pill.currentContext!.findRenderObject()! as RenderBox;
    final centre =
        rest.localToGlobal(rest.size.center(Offset.zero), ancestor: area) +
        _dragged;
    final safe = MediaQuery.paddingOf(context)
        .deflateRect(Offset.zero & area.size)
        .center;
    setState(() {
      _top = centre.dy < safe.dy;
      _end = (centre.dx >= safe.dx) != _rtl;
      _dragged = Offset.zero;
    });
  }

  @override
  Widget build(BuildContext context) {
    final safe = MediaQuery.paddingOf(context);
    final right = _end != _rtl;
    return Stack(
      children: [
        Positioned(
          left: right ? null : safe.left + _gap,
          right: right ? safe.right + _gap : null,
          // A top corner is below the app bar's row, so the pill never
          // covers a back button or an action (build log row 381).
          top: _top ? safe.top + kToolbarHeight + _gap : null,
          // A bottom corner is above where an app's bottom tab bar is, so
          // the pill never covers a tab (build log row 386).
          bottom: _top
              ? null
              : safe.bottom + (widget.lifted ? _bottomBar : 0) + _gap,
          child: GestureDetector(
            key: _pill,
            // The pill's own node says what it is and does; a drag is for
            // the hand only.
            excludeFromSemantics: true,
            // From where the finger went down, so the pill stays under it.
            dragStartBehavior: DragStartBehavior.down,
            onPanUpdate: (d) => setState(() => _dragged += d.delta),
            onPanEnd: (_) => _snap(),
            child: Transform.translate(offset: _dragged, child: widget.child),
          ),
        ),
      ],
    );
  }
}

final ValueNotifier<String?> _quiet = ValueNotifier(null);
final ValueNotifier<bool> _notPicking = ValueNotifier(false);

final ValueNotifier<PluxException?> _noRefusal = ValueNotifier(null);

/// Outside a dev session the release decides: a long wait means no entry screen.
final ValueNotifier<int> _oneApplied = ValueNotifier(1);

/// What the developer can do about a refused dev bundle.
String refusalAdvice(PluxException e) => switch (e.code) {
  PluxErrorCode.unsupportedRequiredFeature =>
    "The app uses a feature this Dev app's runtime does not support. "
        'Update the Dev app, or remove what needs the feature in Studio.',
  _ =>
    'The phone refused the version Studio sent. Fix the cause below; '
        'it opens here as soon as Studio sends one the phone accepts.',
};
