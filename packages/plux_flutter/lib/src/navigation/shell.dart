// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// Tabbed shells (NAV-005, NAV-006, ADR-0040): a shell of the app document
/// shown with one nested `Navigator` per tab, so each tab keeps its own
/// stack, and `switchTab` selects a tab of the enclosing shell.
library;

import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:plux_flutter/src/bundle/fbs/bundle_fbs_generated.dart' as fbs;
import 'package:plux_flutter/src/core/active_release.dart';
import 'package:plux_flutter/src/core/runtime.dart';
import 'package:plux_flutter/src/errors/plux_exception.dart';
import 'package:plux_flutter/src/l10n/locale_controller.dart';
import 'package:plux_flutter/src/l10n/locale_host.dart';
import 'package:plux_flutter/src/render/plux_icon.dart';
import 'package:plux_flutter/src/render/renderer.dart';
import 'package:plux_flutter/src/state/providers.dart';

/// Lets the pages of a shell select one of its tabs.
final class PluxShellScope extends InheritedWidget {
  /// Provides the shell's tab selection.
  const PluxShellScope({
    super.key,
    required this.tabs,
    required this.current,
    required this.onSelect,
    required super.child,
  });

  /// The keys of the shell's tabs, in order.
  final List<String> tabs;

  /// The selected tab's index.
  final int current;

  /// Selects a tab by index.
  final ValueChanged<int> onSelect;

  /// Selects [tab]; false when the shell has no such tab.
  bool select(String tab) {
    final i = tabs.indexOf(tab);
    if (i < 0) return false;
    onSelect(i);
    return true;
  }

  /// The enclosing shell, or null.
  static PluxShellScope? maybeOf(BuildContext context) =>
      context.dependOnInheritedWidgetOfExactType<PluxShellScope>();

  @override
  bool updateShouldNotify(PluxShellScope old) =>
      old.current != current || old.tabs.length != tabs.length;
}

/// Shows the shell [shell] of the app document: a bottom navigation bar
/// of its tabs, each tab a nested `Navigator` that starts at the tab's
/// initial route and keeps its stack while other tabs are shown.
///
/// ```dart
/// MaterialApp(home: PluxScope(child: PluxShell('main')))
/// ```
final class PluxShell extends ConsumerStatefulWidget {
  /// Creates the shell named [shell], starting at [initialTab] or its
  /// first tab.
  const PluxShell(this.shell, {super.key, this.initialTab})
    : body = null,
      currentIndex = null,
      onSelect = null;

  /// The bar of the shell [shell] around [body], for a router that keeps
  /// each tab's stack itself, such as `plux_go_router`'s
  /// `StatefulShellRoute` (ADR-0040): tab [currentIndex] is selected, and
  /// selecting a tab, or a `switchTab` step, calls [onSelect] with its
  /// index.
  const PluxShell.routed(
    this.shell, {
    super.key,
    required Widget this.body,
    required int this.currentIndex,
    required ValueChanged<int> this.onSelect,
  }) : initialTab = null;

  /// The shell's key in the app document.
  final String shell;

  /// The key of the tab shown first.
  final String? initialTab;

  /// The tabs' content when a router keeps their stacks; null when the
  /// shell keeps one `Navigator` per tab.
  final Widget? body;

  /// The selected tab's index when a router keeps the stacks.
  final int? currentIndex;

  /// Selects a tab when a router keeps the stacks.
  final ValueChanged<int>? onSelect;

  @override
  ConsumerState<PluxShell> createState() => _PluxShellState();
}

final class _PluxShellState extends ConsumerState<PluxShell> {
  int? _current;
  final Map<String, GlobalKey<NavigatorState>> _navigators = {};

  /// The keys of the tabs shown so far, whose stacks are kept.
  final Set<String> _shown = {};

  fbs.Shell? _find(ActiveRelease release) {
    for (final s in release.meta('').shells ?? const <fbs.Shell>[]) {
      if (s.key == widget.shell) return s;
    }
    return null;
  }

  /// The runtime this shell is recorded with as on screen.
  PluxRuntime? _runtime;

  late final bool Function(String tab) _show = _showTab;

  /// Shows tab [tab] at its first page, for a dev session's open-screen
  /// (`DEV-011`, build log row 448); false when this shell is not on the
  /// current route or has no such tab.
  bool _showTab(String tab) {
    if (!mounted || !(ModalRoute.of(context)?.isCurrent ?? true)) {
      return false;
    }
    final release = ref.read(activeReleaseProvider);
    final shell = release == null ? null : _find(release);
    final i = [
      for (final t in shell?.tabs ?? const <fbs.ShellTab>[]) t.key ?? '',
    ].indexOf(tab);
    if (i < 0) return false;
    final routed = widget.onSelect;
    if (routed != null) {
      routed(i);
    } else {
      setState(() => _current = i);
      _navigators[tab]?.currentState?.popUntil((r) => r.isFirst);
    }
    return true;
  }

  @override
  void dispose() {
    _runtime?.shellGone(_show);
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final release = ref.watch(activeReleaseProvider);
    final rt = ref.watch(pluxRuntimeProvider);
    if (release == null || rt == null) return const SizedBox.shrink();
    if (!identical(rt, _runtime)) _runtime?.shellGone(_show);
    _runtime = rt..shellShown(widget.shell, _show);
    final shell = _find(release);
    final tabs = shell?.tabs ?? const <fbs.ShellTab>[];
    if (shell == null || tabs.isEmpty) {
      final e = PluxException(
        PluxErrorCode.routeNotFound,
        'the app has no shell ${widget.shell}',
        details: {'route': widget.shell},
      );
      rt.reportProblem(e);
      return rt.config.fallbackBuilder?.call(context, e) ??
          const SizedBox.shrink();
    }
    final keys = [for (final t in tabs) t.key ?? ''];
    final routed = widget.body;
    final current = routed != null
        ? widget.currentIndex!.clamp(0, tabs.length - 1)
        : _current ??= () {
            final i = keys.indexOf(widget.initialTab ?? '');
            return i < 0 ? 0 : i;
          }();
    void select(int i) =>
        routed != null ? widget.onSelect!(i) : setState(() => _current = i);
    final renderer = rt.renderer;
    final env = ref.watch(environmentProvider);
    final locale = ref.watch(localeControllerProvider);
    final labels = renderer is PluxRenderer
        ? [
            for (final t in tabs)
              renderer.shellLabel(release, t, env, locale: locale) ?? '',
          ]
        : [for (final t in tabs) t.key ?? ''];
    final icons = renderer is PluxRenderer
        ? [for (final t in tabs) renderer.shellIcon(release, t)]
        : [for (final _ in tabs) null];
    // A tab's stack is built when the tab is first shown and kept from then
    // on, as plux_go_router's StatefulShellRoute.indexedStack builds its
    // branches: a shell's opening builds one page, not every tab's
    // (RT-011).
    if (routed == null) _shown.add(keys[current]);
    final navigators = [
      if (routed == null)
        for (final t in tabs)
          if (_shown.contains(t.key ?? ''))
            Navigator(
              key: _navigators.putIfAbsent(
                '${t.key}',
                GlobalKey<NavigatorState>.new,
              ),
              onGenerateInitialRoutes: (navigator, _) => [
                rt.router
                    .spec(t.initialRoute ?? '', const {})
                    .toRoute<Object?>(navigator.context),
              ],
            )
          else
            const SizedBox.shrink(),
    ];
    final bar = Scaffold(
      body: routed ?? IndexedStack(index: current, children: navigators),
      bottomNavigationBar: NavigationBar(
        selectedIndex: current,
        onDestinationSelected: select,
        destinations: [
          for (var i = 0; i < tabs.length; i++)
            NavigationDestination(
              icon: icons[i] == null
                  ? const SizedBox.square(dimension: 24)
                  : PluxIcon(icons[i]),
              label: labels[i],
            ),
        ],
      ),
    );
    // The bar takes the app's theme, as the pages do (THM-002, build log
    // row 384).
    // Only the parts of the MediaQuery the bar reads: the keyboard's insets
    // change on every frame of its animation (RT-012).
    final host = Theme.of(context);
    final themed = renderer is PluxRenderer
        ? Theme(
            data: renderer
                .appTheme(
                  release,
                  host: host,
                  dark: renderer.darkIn(
                    env,
                    host,
                    MediaQuery.maybePlatformBrightnessOf(context),
                  ),
                  brand: env.brand,
                  highContrast:
                      MediaQuery.maybeHighContrastOf(context) ?? false,
                  boldText: MediaQuery.maybeBoldTextOf(context) ?? false,
                )
                .material,
            child: bar,
          )
        : bar;
    // It reads in the direction of the locale Plux was given, as the pages
    // do; one that follows the host leaves the host's in force (I18N-004,
    // build log row 388).
    final scaffold = PluxLocaleHost(
      state: locale,
      ownDirection:
          ref.watch(localeReleaseProvider) != null && env.locale != null,
      child: themed,
    );
    return PluxShellScope(
      tabs: keys,
      current: current,
      onSelect: select,
      // A router that keeps the stacks handles the back button itself.
      child: routed != null
          ? scaffold
          : _ShellBack(
              navigator: () => _navigators[keys[current]]?.currentState,
              atFirstTab: current == 0,
              toFirstTab: () => select(0),
              child: scaffold,
            ),
    );
  }
}

/// The back button in a shell that keeps its own stacks: it pops the
/// current tab's stack; at the root of a tab other than the first it
/// returns to the first tab, the shell's start, as Android's bottom
/// navigation does; only at the root of the first tab does it leave the
/// shell (`NAV-005`, build log row 387).
final class _ShellBack extends StatefulWidget {
  const _ShellBack({
    required this.navigator,
    required this.atFirstTab,
    required this.toFirstTab,
    required this.child,
  });

  /// The navigator of the current tab.
  final NavigatorState? Function() navigator;

  /// Whether the first tab is the current one.
  final bool atFirstTab;

  /// Selects the first tab.
  final VoidCallback toFirstTab;

  final Widget child;

  @override
  State<_ShellBack> createState() => _ShellBackState();
}

final class _ShellBackState extends State<_ShellBack> {
  @override
  Widget build(BuildContext context) {
    final inTab = widget.navigator()?.canPop() ?? false;
    return PopScope<Object?>(
      canPop: widget.atFirstTab && !inTab,
      onPopInvokedWithResult: (didPop, _) {
        if (didPop) return;
        final navigator = widget.navigator();
        if (navigator != null && navigator.canPop()) {
          unawaited(navigator.maybePop());
        } else if (!widget.atFirstTab) {
          widget.toFirstTab();
        }
      },
      // A tab's stack changed: whether Back stays in the shell may too.
      child: NotificationListener<NavigationNotification>(
        onNotification: (_) {
          setState(() {});
          return false;
        },
        child: widget.child,
      ),
    );
  }
}

/// The first page of the tab [tab] of the shell [shell]: the tab's initial
/// route, entered in place through its guards, as `PluxShell` shows it. A
/// router adapter shows it at the root of each tab's branch (ADR-0040). A
/// shell or tab the app document lacks shows the fallback and reports
/// `PLX-4100`.
final class PluxShellTab extends ConsumerWidget {
  /// Creates the first page of [tab] in [shell].
  const PluxShellTab(this.shell, this.tab, {super.key});

  /// The shell's key in the app document.
  final String shell;

  /// The tab's key in the shell.
  final String tab;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final release = ref.watch(activeReleaseProvider);
    final rt = ref.watch(pluxRuntimeProvider);
    if (release == null || rt == null) return const SizedBox.shrink();
    String? route;
    for (final s in release.meta('').shells ?? const <fbs.Shell>[]) {
      if (s.key != shell) continue;
      for (final t in s.tabs ?? const <fbs.ShellTab>[]) {
        if (t.key == tab) route = t.initialRoute;
      }
    }
    if (route == null) {
      final e = PluxException(
        PluxErrorCode.routeNotFound,
        'the app has no tab $tab in shell $shell',
        details: {'route': '$shell/$tab'},
      );
      rt.reportProblem(e);
      return rt.config.fallbackBuilder?.call(context, e) ??
          const SizedBox.shrink();
    }
    return rt.router.spec(route, const {}).builder(context);
  }
}
