// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// The seam every Plux navigation goes through (ADR-0040): the
/// operations of NAV-005 over routes Plux describes, with the host's plain
/// `Navigator` as the default; router adapters implement the same
/// interface in their own packages.
library;

import 'package:flutter/material.dart';
import 'package:plux_flutter/src/animation/route_transition.dart';
import 'package:plux_flutter/src/animation/timeline_spec.dart';
import 'package:plux_flutter/src/l10n/locale_host.dart';

/// How a route is shown (NAV-005).
enum PluxPresentation {
  /// A full page.
  page,

  /// A dialog over the current page.
  dialog,

  /// A modal bottom sheet.
  bottomSheet,

  /// A full-screen dialog.
  fullscreenDialog,
}

/// A page transition (NAV-010), as `routeOptions.transition` names it.
enum PluxTransition {
  /// The platform's default; Android's predictive back where supported.
  platform,

  /// A cross-fade.
  fade,

  /// The page slides in from the right, towards the left.
  slideLeft,

  /// The page slides in from the left, towards the right.
  slideRight,

  /// The page slides in from the bottom.
  slideUp,

  /// The page slides in from the top.
  slideDown,

  /// The page grows from the centre.
  scale,

  /// Material's shared-axis transition along the horizontal axis.
  sharedAxis,

  /// The route timeline of the page moves it (ANI-002).
  custom,

  /// No animation.
  none;

  /// The transition a page names, or [platform] for none or one this
  /// runtime does not know.
  static PluxTransition parse(String? name) =>
      PluxTransition.values.asNameMap()[name] ?? platform;
}

/// A route Plux asks the delegate to show: its app-wide name, how it is
/// presented and moves in, and how to build its content.
final class PluxRouteSpec {
  /// Creates a route.
  const PluxRouteSpec({
    required this.name,
    required this.builder,
    this.presentation = PluxPresentation.page,
    this.transition = PluxTransition.platform,
    this.timeline,
    this.dismissible = true,
    this.arguments,
    this.ownSurface = false,
  });

  /// The app-wide route name, the route's `RouteSettings.name`.
  final String name;

  /// Builds the content.
  final WidgetBuilder builder;

  /// How it is shown.
  final PluxPresentation presentation;

  /// How it moves in.
  final PluxTransition transition;

  /// The route timeline of a [PluxTransition.custom] transition.
  final TimelineSpec? timeline;

  /// Whether a dialog or sheet closes when tapped outside or swiped away.
  final bool dismissible;

  /// The route's parameters, as `RouteSettings.arguments`.
  final Object? arguments;

  /// Whether the content paints its own surface: a Plux page does, in its
  /// app's theme (THM-002), so a dialog or sheet route draws none of the
  /// host's beneath it, nor a sheet the host's drag handle. A native screen
  /// or a fallback keeps the host's.
  final bool ownSurface;

  /// The Flutter route that shows this spec, with [settings] when a
  /// `Page` owns it.
  Route<T> toRoute<T>(BuildContext context, {RouteSettings? settings}) {
    settings ??= RouteSettings(name: name, arguments: arguments);
    // The barrier is labelled in the page's locale, not the host's.
    final labels = effectiveMaterialLocalizations(context);
    switch (presentation) {
      case PluxPresentation.dialog:
        return DialogRoute<T>(
          context: context,
          settings: settings,
          barrierDismissible: dismissible,
          barrierLabel: labels?.modalBarrierDismissLabel,
          builder: (c) => ownSurface
              ? Dialog(
                  backgroundColor: Colors.transparent,
                  elevation: 0,
                  child: builder(c),
                )
              : Dialog(child: builder(c)),
        );
      case PluxPresentation.bottomSheet:
        return ModalBottomSheetRoute<T>(
          settings: settings,
          barrierLabel:
              labels?.scrimLabel ??
              Localizations.of<MaterialLocalizations>(
                context,
                MaterialLocalizations,
              )?.scrimLabel,
          isDismissible: dismissible,
          enableDrag: dismissible,
          isScrollControlled: true,
          backgroundColor: ownSurface ? Colors.transparent : null,
          elevation: ownSurface ? 0 : null,
          // The host's handle would float above the page's own surface,
          // which draws its app theme's instead (build log row 393).
          showDragHandle: ownSurface ? false : null,
          builder: builder,
        );
      case PluxPresentation.fullscreenDialog:
        return MaterialPageRoute<T>(
          settings: settings,
          fullscreenDialog: true,
          builder: builder,
        );
      case PluxPresentation.page:
        return PluxPageRoute<T>(
          settings: settings,
          transition: timeline == null ? transition : PluxTransition.custom,
          timeline: timeline,
          builder: builder,
        );
    }
  }
}

/// The page route of a Plux page: Material's, with the page's transition
/// (NAV-010). The platform default uses Android's predictive-back
/// transition, which follows the back gesture on Android 14 and later and
/// fades forwards elsewhere on Android; other platforms keep the host
/// theme's. While a page moves in or out it is drawn from a snapshot,
/// unless [allowSnapshotting] is false (ADR-0119).
final class PluxPageRoute<T> extends MaterialPageRoute<T> {
  /// Creates the route.
  PluxPageRoute({
    required super.builder,
    required this.transition,
    this.timeline,
    super.settings,
    super.allowSnapshotting,
  });

  /// The transition.
  final PluxTransition transition;

  /// The route timeline that moves the page when [transition] is custom
  /// (NAV-010).
  final TimelineSpec? timeline;

  @override
  Duration get transitionDuration => switch ((transition, timeline)) {
    (PluxTransition.none, _) => Duration.zero,
    (PluxTransition.custom, final TimelineSpec t) => Duration(
      microseconds: t.durationUs,
    ),
    _ => super.transitionDuration,
  };

  @override
  Duration get reverseTransitionDuration => switch ((transition, timeline)) {
    (PluxTransition.none, _) => Duration.zero,
    (PluxTransition.custom, final TimelineSpec t) => Duration(
      microseconds: t.durationUs,
    ),
    _ => super.reverseTransitionDuration,
  };

  @override
  Widget buildTransitions(
    BuildContext context,
    Animation<double> animation,
    Animation<double> secondaryAnimation,
    Widget child,
  ) {
    if (transition == PluxTransition.none) return child;
    final moving = _SnapshotWhileMoving(
      animation: animation,
      secondaryAnimation: secondaryAnimation,
      enabled: allowSnapshotting && !popGestureInProgress,
      child: child,
    );
    Widget slideIn(Offset from) => SlideTransition(
      position: Tween(
        begin: from,
        end: Offset.zero,
      ).chain(CurveTween(curve: Curves.easeOutCubic)).animate(animation),
      child: moving,
    );
    switch (transition) {
      case PluxTransition.platform:
        if (Theme.of(context).platform == TargetPlatform.android) {
          return const PredictiveBackPageTransitionsBuilder().buildTransitions(
            this,
            context,
            animation,
            secondaryAnimation,
            moving,
          );
        }
        return super.buildTransitions(
          context,
          animation,
          secondaryAnimation,
          moving,
        );
      case PluxTransition.fade:
        return FadeTransition(opacity: animation, child: moving);
      case PluxTransition.slideLeft:
        return slideIn(const Offset(1, 0));
      case PluxTransition.slideRight:
        return slideIn(const Offset(-1, 0));
      case PluxTransition.slideUp:
        return slideIn(const Offset(0, 1));
      case PluxTransition.slideDown:
        return slideIn(const Offset(0, -1));
      case PluxTransition.scale:
        return ScaleTransition(
          scale: CurveTween(curve: Curves.easeOutCubic).animate(animation),
          child: moving,
        );
      case PluxTransition.sharedAxis:
        // The incoming page fades in while moving 30 logical pixels along
        // the axis; the outgoing one fades out (Material motion).
        return FadeTransition(
          opacity: CurveTween(curve: Curves.easeOut).animate(animation),
          child: AnimatedBuilder(
            animation: animation,
            builder: (_, c) => Transform.translate(
              offset: Offset(30 * (1 - animation.value), 0),
              child: c,
            ),
            child: FadeTransition(
              opacity: ReverseAnimation(secondaryAnimation),
              child: moving,
            ),
          ),
        );
      case PluxTransition.custom:
        final t = timeline;
        return t == null
            ? moving
            : buildRouteTimeline(context, t, animation, moving);
      case PluxTransition.none:
        return child;
    }
  }
}

/// Draws [child] from a snapshot while its route moves in or out, or while
/// the next route moves over it, and live again once it stops: the phone's
/// renderer (Impeller) keeps no raster cache, so each frame of a transition
/// drew both pages again in full — 6.5–18 ms of raster a frame on the
/// mid-tier phone, against an 8.3 ms frame at 120 Hz (ADR-0119). This is how
/// Flutter's zoom transition draws its pages. The page holds still for the
/// transition; one with a platform view is drawn live
/// ([SnapshotMode.permissive]), and so is a page the user drags back with
/// a gesture.
final class _SnapshotWhileMoving extends StatefulWidget {
  const _SnapshotWhileMoving({
    required this.animation,
    required this.secondaryAnimation,
    required this.enabled,
    required this.child,
  });

  final Animation<double> animation;
  final Animation<double> secondaryAnimation;

  /// Whether the route allows a snapshot now.
  final bool enabled;

  final Widget child;

  @override
  State<_SnapshotWhileMoving> createState() => _SnapshotWhileMovingState();
}

final class _SnapshotWhileMovingState extends State<_SnapshotWhileMoving> {
  final _controller = SnapshotController();

  @override
  void initState() {
    super.initState();
    widget.animation.addStatusListener(_status);
    widget.secondaryAnimation.addStatusListener(_status);
    _update();
  }

  @override
  void didUpdateWidget(_SnapshotWhileMoving old) {
    super.didUpdateWidget(old);
    if (old.animation != widget.animation) {
      old.animation.removeStatusListener(_status);
      widget.animation.addStatusListener(_status);
    }
    if (old.secondaryAnimation != widget.secondaryAnimation) {
      old.secondaryAnimation.removeStatusListener(_status);
      widget.secondaryAnimation.addStatusListener(_status);
    }
    _update();
  }

  @override
  void dispose() {
    widget.animation.removeStatusListener(_status);
    widget.secondaryAnimation.removeStatusListener(_status);
    _controller.dispose();
    super.dispose();
  }

  void _status(AnimationStatus _) => _update();

  void _update() {
    final moving =
        widget.animation.isAnimating || widget.secondaryAnimation.isAnimating;
    _controller.allowSnapshotting = widget.enabled && moving;
  }

  @override
  Widget build(BuildContext context) => SnapshotWidget(
    controller: _controller,
    mode: SnapshotMode.permissive,
    autoresize: true,
    child: widget.child,
  );
}

/// The seam every navigation goes through (ADR-0040). Plux resolves the
/// route, runs its checks and builds a [PluxRouteSpec]; the delegate
/// changes the navigation stack. Implementations never throw into Plux
/// for a stack that cannot change: they return false or null.
abstract interface class PluxNavigationDelegate {
  /// Pushes [route]; completes with the value it pops with.
  Future<T?> push<T extends Object?>(BuildContext context, PluxRouteSpec route);

  /// Replaces the current route with [route].
  Future<T?> replace<T extends Object?>(
    BuildContext context,
    PluxRouteSpec route,
  );

  /// Clears the stack, then pushes [route].
  Future<T?> clearAndPush<T extends Object?>(
    BuildContext context,
    PluxRouteSpec route,
  );

  /// Pops routes until the route named [name] is on top, or only the first
  /// route is left.
  void popUntil(BuildContext context, String name);

  /// Pops the route of [context] with [result]; false when there is
  /// nothing to pop.
  bool pop(BuildContext context, [Object? result]);
}

/// The default delegate: the nearest `Navigator`, with the plain API, so
/// it needs no router and works in any app, `MaterialApp.router` apps
/// included (NAV-006).
final class PluxNavigatorDelegate implements PluxNavigationDelegate {
  /// Creates the delegate.
  const PluxNavigatorDelegate();

  @override
  Future<T?> push<T extends Object?>(
    BuildContext context,
    PluxRouteSpec route,
  ) => Navigator.of(context).push<T>(route.toRoute<T>(context));

  @override
  Future<T?> replace<T extends Object?>(
    BuildContext context,
    PluxRouteSpec route,
  ) =>
      Navigator.of(context)
          .pushReplacement<T, Object?>(route.toRoute<T>(context));

  @override
  Future<T?> clearAndPush<T extends Object?>(
    BuildContext context,
    PluxRouteSpec route,
  ) =>
      Navigator.of(context)
          .pushAndRemoveUntil<T>(route.toRoute<T>(context), (_) => false);

  @override
  void popUntil(BuildContext context, String name) =>
      Navigator.of(context)
          .popUntil((r) => r.isFirst || r.settings.name == name);

  @override
  bool pop(BuildContext context, [Object? result]) {
    final nav = Navigator.of(context);
    if (!nav.canPop()) return false;
    nav.pop(result);
    return true;
  }
}
