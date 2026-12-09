// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// The small pill that says whether the phone is live with Studio (DEV-020).
library;

import 'package:flutter/material.dart';
import 'package:plux_dev/src/ui/theme.dart';
import 'package:plux_devtools/plux_devtools.dart';
import 'package:plux_flutter/plux_flutter.dart';

/// The link state [session] shows: its pairing's link, or connecting while a
/// pairing is under way and none is in place yet — the kept version runs
/// meanwhile (ADR-0119), and "Offline" would say the phone is not joining.
/// Listen to `Listenable.merge([session.link, session.state])`.
DevLinkState? shownLinkOf(PluxDevSession session) =>
    session.link.value ??
    (session.state.value is PluxDevPairingNow ? DevLinkState.connecting : null);

/// The words and colour of a link state; null is no session. A session that
/// ended says so: "Offline" read like a network fault while the phone was
/// joining Studio again (build log #277).
(String, Color) statusOf(DevLinkState? state) => switch (state) {
  DevLinkState.live => ('Live', DevColors.live),
  DevLinkState.connecting => ('Connecting', DevColors.warn),
  DevLinkState.reconnecting => ('Reconnecting', DevColors.warn),
  DevLinkState.ended => ('Session ended', DevColors.muted),
  null => ('Offline', DevColors.muted),
};

/// "Live", "Connecting", "Reconnecting", "Session ended" or "Offline", with a
/// coloured dot that pulses while the phone connects.
final class StatusPill extends StatefulWidget {
  /// Creates the pill for [state].
  const StatusPill({
    super.key,
    required this.state,
    this.onTap,
    this.translucent = false,
  });

  /// Where the link stands; null when the phone is in no session.
  final DevLinkState? state;

  /// Runs on a tap.
  final VoidCallback? onTap;

  /// Whether the pill floats over content: nearly opaque, with a hairline
  /// edge, so it reads on any screen. It draws no blur: a backdrop filter
  /// cost about 0.7 ms of raster in every frame that moved beneath it, and
  /// 9.2 ms a frame for about 20 s after an app opened (ADR-0119).
  final bool translucent;

  @override
  State<StatusPill> createState() => _StatusPillState();
}

final class _StatusPillState extends State<StatusPill>
    with SingleTickerProviderStateMixin {
  late final AnimationController _pulse = AnimationController(
    vsync: this,
    duration: const Duration(milliseconds: 900),
  );

  bool get _connecting =>
      widget.state == DevLinkState.connecting ||
      widget.state == DevLinkState.reconnecting;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _sync();
  }

  @override
  void didUpdateWidget(StatusPill old) {
    super.didUpdateWidget(old);
    _sync();
  }

  void _sync() {
    final still = MediaQuery.maybeDisableAnimationsOf(context) ?? false;
    if (_connecting && !still) {
      if (!_pulse.isAnimating) _pulse.repeat(reverse: true);
    } else {
      _pulse
        ..stop()
        ..value = 1;
    }
  }

  @override
  void dispose() {
    _pulse.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final (label, colour) = statusOf(widget.state);
    // A node of its own, the pill's size: without `container` the label merged
    // into the screen's node and a screen reader framed the whole screen; the
    // tap is passed on because `excludeSemantics` drops the InkWell's (build
    // log row 353).
    return Semantics(
      container: true,
      label: 'Connection: $label',
      button: widget.onTap != null,
      onTap: widget.onTap,
      liveRegion: true,
      excludeSemantics: true,
      child: Material(
        color: widget.translucent
            ? Color.alphaBlend(
                colour.withValues(alpha: 0.14),
                DevColors.surface.withValues(alpha: 0.88),
              )
            : Color.alphaBlend(
                colour.withValues(alpha: 0.12),
                DevColors.surface,
              ),
        shape: StadiumBorder(
          side: widget.translucent
              ? BorderSide(color: DevColors.ink.withValues(alpha: 0.08))
              : BorderSide.none,
        ),
        child: InkWell(
          customBorder: const StadiumBorder(),
          onTap: widget.onTap,
          child: ConstrainedBox(
            constraints: const BoxConstraints(minHeight: 30),
            child: Padding(
              padding: const EdgeInsets.symmetric(horizontal: 12),
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  FadeTransition(
                    opacity: Tween<double>(begin: 0.35, end: 1).animate(_pulse),
                    child: DecoratedBox(
                      decoration: BoxDecoration(
                        color: colour,
                        shape: BoxShape.circle,
                      ),
                      child: const SizedBox.square(dimension: 7),
                    ),
                  ),
                  const SizedBox(width: 6),
                  Text(
                    label,
                    style: TextStyle(
                      color: colour == DevColors.muted
                          ? DevColors.muted
                          : Color.lerp(colour, DevColors.ink, 0.25),
                      fontWeight: FontWeight.w600,
                      fontSize: 13,
                    ),
                  ),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}
