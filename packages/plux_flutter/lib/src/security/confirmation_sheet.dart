// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// The runtime's own sheet for a general confirmation (SEC-028, ADR-0145). It
/// lies above every plugin, shows the title and every line, and lets the
/// person confirm only after the last line was visible.
library;

import 'dart:async';

import 'package:flutter/material.dart';
import 'package:plux_flutter/src/mini/contained.dart';
import 'package:plux_flutter/src/security/confirmation_guard.dart';
import 'package:plux_flutter/src/security/confirmation_words.dart';

/// Asks a person to confirm a content.
abstract interface class ContentConfirmer {
  /// Shows [spoken] and returns whether the person confirmed it. With
  /// [refuseWatched] it cannot be confirmed while somebody may be watching;
  /// otherwise the person is warned first.
  Future<bool> confirmContent(
    BuildContext context,
    SpokenConfirmation spoken, {
    required bool refuseWatched,
  });
}

/// The confirmer that shows [ConfirmationSheet].
final class SheetContentConfirmer implements ContentConfirmer {
  /// Creates the confirmer.
  const SheetContentConfirmer({this.guard = const PlatformConfirmationGuard()});

  /// Tells whether somebody may be watching.
  final ConfirmationGuard guard;

  @override
  Future<bool> confirmContent(
    BuildContext context,
    SpokenConfirmation spoken, {
    required bool refuseWatched,
  }) async {
    await guard.start();
    try {
      if (!context.mounted) return false;
      final confirmed = await showModalBottomSheet<bool>(
        context: context,
        isScrollControlled: true,
        useSafeArea: true,
        useRootNavigator: !PluxContained.of(context),
        builder: (_) => ConfirmationSheet(
          spoken: spoken,
          guard: guard,
          refuseWatched: refuseWatched,
        ),
      );
      return confirmed ?? false;
    } finally {
      await guard.stop();
    }
  }
}

/// The sheet itself.
final class ConfirmationSheet extends StatefulWidget {
  /// Creates the sheet.
  const ConfirmationSheet({
    required this.spoken,
    required this.guard,
    required this.refuseWatched,
    super.key,
  });

  /// What is confirmed, as it is said.
  final SpokenConfirmation spoken;

  /// Tells whether somebody may be watching.
  final ConfirmationGuard guard;

  /// Whether it cannot be confirmed while somebody may be watching.
  final bool refuseWatched;

  @override
  State<ConfirmationSheet> createState() => _ConfirmationSheetState();
}

class _ConfirmationSheetState extends State<ConfirmationSheet> {
  bool _read = false;
  bool _watched = false;
  bool _warned = false;
  bool _busy = false;
  Timer? _timer;

  @override
  void initState() {
    super.initState();
    unawaited(_look());
    // A recording can begin while the person reads.
    _timer = Timer.periodic(
      const Duration(seconds: 1),
      (_) => unawaited(_look()),
    );
  }

  @override
  void dispose() {
    _timer?.cancel();
    super.dispose();
  }

  Future<bool> _look() async {
    final watched = await widget.guard.watched();
    if (mounted && watched != _watched) setState(() => _watched = watched);
    return watched;
  }

  // The rows end where nothing is left to scroll. Once seen stays seen.
  bool _scrolled(ScrollMetrics metrics) {
    if (!_read && metrics.extentAfter < 1) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) setState(() => _read = true);
      });
    }
    return false;
  }

  Future<void> _confirm() async {
    if (_busy) return;
    _busy = true;
    try {
      // The touch itself tells whether another window lies above.
      final watched = await _look();
      if (!mounted) return;
      if (watched && (widget.refuseWatched || !_warned)) {
        setState(() => _warned = true);
        return;
      }
      // Something that lies above this sheet hides what is confirmed.
      if (ModalRoute.of(context)?.isCurrent ?? true) {
        Navigator.of(context).pop(true);
      }
    } finally {
      _busy = false;
    }
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final locale = widget.spoken.locale;
    final strings = locale.strings;
    final refused = _watched && widget.refuseWatched;
    return Directionality(
      textDirection: locale.direction,
      child: Semantics(
        scopesRoute: true,
        namesRoute: true,
        explicitChildNodes: true,
        label: widget.spoken.title,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Flexible(
              child: NotificationListener<ScrollMetricsNotification>(
                onNotification: (n) => _scrolled(n.metrics),
                child: NotificationListener<ScrollNotification>(
                  onNotification: (n) => _scrolled(n.metrics),
                  child: Scrollbar(
                    child: SingleChildScrollView(
                      primary: true,
                      padding: const EdgeInsets.fromLTRB(24, 24, 24, 8),
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.stretch,
                        children: [
                          Semantics(
                            header: true,
                            child: Text(
                              widget.spoken.title,
                              style: theme.textTheme.titleLarge,
                            ),
                          ),
                          const SizedBox(height: 16),
                          for (final line in widget.spoken.lines) _Line(line),
                        ],
                      ),
                    ),
                  ),
                ),
              ),
            ),
            Padding(
              padding: const EdgeInsets.fromLTRB(24, 8, 24, 16),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  if (_watched)
                    Padding(
                      padding: const EdgeInsets.only(bottom: 8),
                      child: Semantics(
                        liveRegion: true,
                        child: Text(
                          strings[refused
                              ? 'plux.confirm.refused'
                              : 'plux.confirm.watched'],
                          style: theme.textTheme.bodyMedium?.copyWith(
                            color: theme.colorScheme.error,
                          ),
                        ),
                      ),
                    )
                  else if (!_read)
                    Padding(
                      padding: const EdgeInsets.only(bottom: 8),
                      child: Text(
                        strings['plux.confirm.scroll'],
                        style: theme.textTheme.bodyMedium,
                      ),
                    ),
                  FilledButton(
                    onPressed: _read && !refused ? _confirm : null,
                    child: Text(strings['plux.confirm.confirm']),
                  ),
                  const SizedBox(height: 8),
                  TextButton(
                    onPressed: () => Navigator.of(context).pop(false),
                    child: Text(strings['plux.confirm.cancel']),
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

class _Line extends StatelessWidget {
  const _Line(this.line);

  final ConfirmationLine line;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final direction = Directionality.of(context);
    return MergeSemantics(
      child: Padding(
        padding: const EdgeInsets.symmetric(vertical: 6),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Text(line.label, style: theme.textTheme.labelMedium),
            Text(
              line.value,
              style: theme.textTheme.titleMedium,
              textDirection: line.leftToRight ? TextDirection.ltr : null,
              // An account number still stands on the side of its label.
              textAlign: line.leftToRight && direction == TextDirection.rtl
                  ? TextAlign.right
                  : TextAlign.start,
            ),
          ],
        ),
      ),
    );
  }
}
