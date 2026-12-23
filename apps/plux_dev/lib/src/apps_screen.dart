// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// The signed-in phone's apps (DEV-001, ADR-0104): the ones open in Studio
/// are marked live; a tap opens the app at its entry screen, joined to the
/// Studio session. The apps the phone keeps are marked with when they were
/// last updated, and listed even when Studio's server cannot be reached
/// (DEV-004, ADR-0118).
library;

import 'dart:async';

import 'package:flutter/material.dart';
import 'package:plux_dev/src/connect_screen.dart';
import 'package:plux_dev/src/ui/theme.dart';
import 'package:plux_flutter/plux_flutter.dart';

/// How often the list asks which apps are open in Studio while it shows.
const Duration appsRefresh = Duration(seconds: 15);

/// The list of apps.
final class AppsScreen extends StatefulWidget {
  /// Creates the screen.
  const AppsScreen({
    super.key,
    required this.account,
    required this.load,
    required this.onOpen,
    required this.onScan,
    required this.onSignOut,
    this.kept,
  });

  /// Whom the phone is signed in as.
  final DevPhoneAccount account;

  /// Loads the apps.
  final Future<List<DevPhoneApp>> Function() load;

  /// Opens an app; completes once it runs, or failed (and said why).
  final Future<void> Function(DevPhoneApp app) onOpen;

  /// Scans a code: a session's pairing code opens its app at once.
  final Future<void> Function() onScan;

  /// Signs the phone out.
  final Future<void> Function() onSignOut;

  /// The apps the phone keeps, read after [load] (which forgets those the
  /// server no longer lists); none when null.
  final Future<List<PluxKeptDevApp>> Function()? kept;

  @override
  State<AppsScreen> createState() => _AppsScreenState();
}

final class _AppsScreenState extends State<AppsScreen> {
  List<DevPhoneApp>? _apps;
  Map<String, PluxKeptDevApp> _kept = const {};
  String? _error;
  String? _opening;
  Timer? _refresh;
  late final AppLifecycleListener _lifecycle;

  @override
  void initState() {
    super.initState();
    _lifecycle = AppLifecycleListener(onResume: () => unawaited(_reload()));
    _refresh = Timer.periodic(appsRefresh, (_) => unawaited(_reload()));
    unawaited(_reload());
  }

  @override
  void dispose() {
    _refresh?.cancel();
    _lifecycle.dispose();
    super.dispose();
  }

  Future<void> _reload() async {
    List<DevPhoneApp>? apps;
    DevPhoneException? failed;
    try {
      apps = await widget.load();
    } on DevPhoneException catch (e) {
      failed = e;
    }
    final kept =
        await (widget.kept?.call() ?? Future.value(const <PluxKeptDevApp>[]));
    if (!mounted) return;
    setState(() {
      _kept = {for (final k in kept) k.appId: k};
      if (failed == null) {
        _apps = apps;
        _error = null;
        return;
      }
      _error = switch (failed.failure) {
        DevPhoneFailure.unreachable =>
          kept.isEmpty
              ? "Studio's server can't be reached. Pull to try again."
              : "Studio's server can't be reached: the apps kept on this phone open without it. Pull to try again.",
        DevPhoneFailure.proofRefused => proofRefusedText,
        _ => failed.message,
      };
      // Without the server's list, the kept apps are the list.
      _apps ??= kept.isEmpty
          ? null
          : [
              for (final k in kept)
                DevPhoneApp(id: k.appId, name: k.name, live: false),
            ];
    });
  }

  Future<void> _open(DevPhoneApp app) async {
    if (_opening != null) return;
    setState(() => _opening = app.id);
    try {
      await widget.onOpen(app);
    } finally {
      if (mounted) setState(() => _opening = null);
    }
  }

  String get _whom => [
    widget.account.userDisplay,
    widget.account.organizationName,
  ].where((s) => s.isNotEmpty).join(' · ');

  @override
  Widget build(BuildContext context) {
    final text = Theme.of(context).textTheme;
    final apps = _apps;
    return Scaffold(
      body: RefreshIndicator(
        onRefresh: _reload,
        edgeOffset: 120,
        child: CustomScrollView(
          physics: const AlwaysScrollableScrollPhysics(
            parent: BouncingScrollPhysics(),
          ),
          slivers: [
            // A large title that settles into the toolbar as the list
            // scrolls; the person stays named under it.
            SliverAppBar.large(
              title: const Text('Your apps'),
              actions: [
                IconButton(
                  key: const Key('scan'),
                  tooltip: 'Scan a code',
                  onPressed: widget.onScan,
                  icon: const Icon(Icons.qr_code_scanner_rounded),
                ),
                PopupMenuButton<String>(
                  key: const Key('menu'),
                  tooltip: 'More',
                  icon: const Icon(Icons.more_horiz_rounded),
                  onSelected: (v) {
                    if (v == 'sign-out') unawaited(widget.onSignOut());
                  },
                  itemBuilder: (_) => const [
                    PopupMenuItem(
                      value: 'sign-out',
                      child: Text('Sign this phone out'),
                    ),
                  ],
                ),
                const SizedBox(width: 8),
              ],
            ),
            SliverPadding(
              padding: const EdgeInsets.fromLTRB(
                DevSizes.page,
                0,
                DevSizes.page,
                DevSizes.page,
              ),
              sliver: SliverList.list(
                children: [
                  if (_whom.isNotEmpty) ...[
                    _Whom(text: _whom),
                    const SizedBox(height: 20),
                  ],
                  if (_error case final error?)
                    Padding(
                      padding: const EdgeInsets.only(bottom: 12),
                      child: Text(
                        error,
                        style: text.bodyMedium?.copyWith(
                          color: DevColors.danger,
                        ),
                      ),
                    ),
                  if (apps == null && _error == null)
                    const Padding(
                      padding: EdgeInsets.all(40),
                      child: Center(child: CircularProgressIndicator()),
                    )
                  else if (apps != null && apps.isEmpty)
                    DevCard(
                      raised: false,
                      child: Text(
                        'This organisation has no apps yet. Create one in Studio.',
                        style: text.bodyLarge,
                      ),
                    )
                  else
                    for (final app in apps ?? const <DevPhoneApp>[]) ...[
                      _AppTile(
                        app: app,
                        kept: _kept[app.id],
                        opening: _opening == app.id,
                        onTap: () => _open(app),
                      ),
                      const SizedBox(height: 10),
                    ],
                  const SizedBox(height: 14),
                  Text(
                    'Open an app in Studio, then tap it here. It opens at its entry screen, live. A kept app opens without Studio, as Studio last sent it.',
                    style: text.bodySmall,
                    textAlign: TextAlign.center,
                  ),
                ],
              ),
            ),
          ],
        ),
      ),
    );
  }
}

/// The colour of an app's initial, the same for the same app.
Color appTint(String id) {
  const tints = [
    Color(0xFF5B3DF5),
    Color(0xFF0EA5E9),
    Color(0xFF10B981),
    Color(0xFFF59E0B),
    Color(0xFFEC4899),
    Color(0xFF8B5CF6),
  ];
  return tints[id.codeUnits.fold(0, (a, b) => a + b) % tints.length];
}

/// When a kept app was last updated, in the phone's time: "8 Dec, 14:05".
String keptWhen(DateTime at) {
  const months = [
    'Jan',
    'Feb',
    'Mar',
    'Apr',
    'May',
    'Jun',
    'Jul',
    'Aug',
    'Sep',
    'Oct',
    'Nov',
    'Dec',
  ];
  final t = at.toLocal();
  String two(int n) => n.toString().padLeft(2, '0');
  return '${t.day} ${months[t.month - 1]}, ${two(t.hour)}:${two(t.minute)}';
}

/// What an app's tile says of it: open in Studio or not, and kept or not.
String appStatus(DevPhoneApp app, PluxKeptDevApp? kept) {
  final when = kept == null ? null : keptWhen(kept.updatedAt);
  return switch ((app.live, when)) {
    (true, null) => 'Open in Studio',
    (true, final w?) => 'Open in Studio · kept, updated $w',
    (false, null) => 'Not open in Studio',
    (false, final w?) => 'Kept, updated $w',
  };
}

final class _AppTile extends StatelessWidget {
  const _AppTile({
    required this.app,
    required this.kept,
    required this.opening,
    required this.onTap,
  });

  final DevPhoneApp app;
  final PluxKeptDevApp? kept;
  final bool opening;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final text = Theme.of(context).textTheme;
    final tint = appTint(app.id);
    final initial = app.name.isEmpty
        ? '?'
        : app.name.characters.first.toUpperCase();
    final status = appStatus(app, kept);
    return Semantics(
      button: true,
      label: '${app.name}, $status',
      enabled: !opening,
      // Passed on because `excludeSemantics` drops the card's own tap.
      onTap: opening ? null : onTap,
      excludeSemantics: true,
      child: DevCard(
        key: Key('app-${app.id}'),
        padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 12),
        onTap: opening ? null : onTap,
        child: Row(
          children: [
            DecoratedBox(
              decoration: BoxDecoration(
                color: tint.withValues(alpha: 0.12),
                borderRadius: BorderRadius.circular(12),
              ),
              child: SizedBox.square(
                dimension: 42,
                child: Center(
                  child: Text(
                    initial,
                    style: TextStyle(
                      color: tint,
                      fontSize: 18,
                      fontWeight: FontWeight.w700,
                    ),
                  ),
                ),
              ),
            ),
            const SizedBox(width: 14),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(app.name, style: text.titleMedium),
                  const SizedBox(height: 4),
                  Row(
                    children: [
                      DecoratedBox(
                        decoration: BoxDecoration(
                          color: app.live
                              ? DevColors.live
                              : kept != null
                              ? DevColors.muted
                              : DevColors.line,
                          shape: BoxShape.circle,
                        ),
                        child: const SizedBox.square(dimension: 8),
                      ),
                      const SizedBox(width: 6),
                      // Wraps rather than cuts off: the kept time is the
                      // point of the line (build log row 408).
                      Flexible(child: Text(status, style: text.bodySmall)),
                    ],
                  ),
                ],
              ),
            ),
            if (opening)
              const SizedBox.square(
                dimension: 20,
                child: CircularProgressIndicator(strokeWidth: 2),
              )
            else
              const Icon(Icons.chevron_right_rounded, color: DevColors.muted),
          ],
        ),
      ),
    );
  }
}

/// Whom the phone is signed in as: a small chip under the title.
final class _Whom extends StatelessWidget {
  const _Whom({required this.text});

  final String text;

  @override
  Widget build(BuildContext context) => Row(
    children: [
      const Icon(Icons.verified_user_outlined, size: 16, color: DevColors.live),
      const SizedBox(width: 6),
      Flexible(
        child: Text(
          text,
          style: Theme.of(context).textTheme.bodyMedium,
          overflow: TextOverflow.ellipsis,
        ),
      ),
    ],
  );
}
