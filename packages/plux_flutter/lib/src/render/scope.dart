// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// What the nodes of a page, a component instance or a template item
/// render with (ADR-0031), and the page state they subscribe to
/// (ADR-0008, RT-012).
library;

import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:http/http.dart' as http;
import 'package:plux_flutter/src/actions/engine.dart';
import 'package:plux_flutter/src/animation/registry.dart';
import 'package:plux_flutter/src/assets/icon_fonts.dart';
import 'package:plux_flutter/src/assets/image_providers.dart';
import 'package:plux_flutter/src/bundle/fbs/bundle_fbs_generated.dart' as fbs;
import 'package:plux_flutter/src/core/active_release.dart';
import 'package:plux_flutter/src/core/app_state.dart';
import 'package:plux_flutter/src/errors/plux_exception.dart';
import 'package:plux_flutter/src/experiments/experiment_service.dart';
import 'package:plux_flutter/src/native_catalogue/registration.dart';
import 'package:plux_flutter/src/pxl/types.dart';
import 'package:plux_flutter/src/render/node_context.dart';
import 'package:plux_flutter/src/render/sections.dart';
import 'package:plux_flutter/src/render/values.dart';
import 'package:plux_flutter/src/state/scope_state.dart';

/// One instance of a page, component or action run on screen: the key of
/// its state (STA-001).
final class PageInstance {
  /// Creates an instance with the [initial] state, or the values [model]
  /// gives: stored, migrated or default, and computed (STA-003, STA-004);
  /// an entry in [keep] starts with that value.
  PageInstance(this.initial, {this.model, this.keep = const {}});

  /// The declared initial state, by entry name, when there is no [model].
  final Map<String, Object?> initial;

  /// The instance's declarations and services.
  final ScopeModel? model;

  /// The values it takes over, by entry name: a page of a hot-applied dev
  /// bundle from the page it replaces (DEV-010).
  final Map<String, Object?> keep;
}

/// The state of a page, component or run instance (STA-001). Nodes
/// subscribe with `select` on the paths their bindings read (RT-012).
final class PageStateNotifier extends Notifier<Map<String, Object?>>
    with ScopeValues {
  /// Creates the state of [instance].
  PageStateNotifier(this.instance);

  /// The instance.
  final PageInstance instance;

  @override
  ScopeModel? get model => instance.model;

  @override
  Map<String, Object?> build() => instance.model == null
      ? instance.initial
      : initialValues(keep: instance.keep);

  /// Whether the state still exists: it ends with its page, or with the
  /// container when the runtime closes first.
  bool get live => ref.mounted;
}

/// The state of each page, component and run instance, disposed with it.
final pageStateProvider = NotifierProvider.autoDispose
    .family<PageStateNotifier, Map<String, Object?>, PageInstance>(
      PageStateNotifier.new,
      dependencies: [
        appStateProvider,
        pluginStateProvider,
        appUserRootProvider,
      ],
    );

/// The revision of a data source: a node that reads the source watches it,
/// so a load, a refresh or a failure builds again only the nodes that show
/// the source, as a state change does (RT-012, ADR-0119); the page itself
/// does not build again.
final dataSourceRevisionProvider = NotifierProvider.autoDispose
    .family<DataSourceRevision, int, Listenable>(DataSourceRevision.new);

/// Counts the changes of one data source while a node watches it.
final class DataSourceRevision extends Notifier<int> {
  /// Creates the count of [source], the source's controller.
  DataSourceRevision(this.source);

  /// The source's controller.
  final Listenable source;

  @override
  int build() {
    source.addListener(_changed);
    ref.onDispose(() => source.removeListener(_changed));
    return 0;
  }

  void _changed() => state++;
}

/// What the renderer provides to every node: icons (THM-005), images of
/// the release and URLs (RT-014), and the fallback of failed pages and
/// components (RT-020).
abstract interface class RenderServices {
  /// Assigns experiment variants and records their exposure for `Variant`
  /// nodes (ABT-002).
  ExperimentService get experiments;

  /// Icon [name] of [set] for a node of [scope], from the icon font of
  /// its bundle or the app's; null, reported, when there is none.
  PluxIconSource? icon(RenderScope scope, String name, String set);

  /// An image for a node of [scope]: an asset of the release by ID, or a
  /// URL on a domain the plugin declares; null, reported, when there is
  /// none it may show.
  ImageProvider<Object>? image(RenderScope scope, {String? asset, String? url});

  /// The stored file of the media asset [url], `asset:<key>`, for a node of
  /// [scope]: the asset its plugin lists under that key in `dynamicAssets`
  /// (AST-004), fetched from Plux storage first when it is delivered on
  /// demand and not yet on this device (AST-005, ADR-0122), and checked
  /// against its signed hash once per process. Null, reported, when the key
  /// names no listed asset or its file cannot be had.
  Future<String?> assetFile(RenderScope scope, String url);

  /// An HTTP client for a node of [scope] to fetch [url] with: the
  /// renderer's pinned client when [url] is HTTPS on a domain the plugin
  /// declares (SEC-080, AST-002); else null, reported (PLX-6030).
  http.Client? remoteClient(RenderScope scope, String url);

  /// Whether media must be downloaded through the pinned client before it
  /// plays (`pinnedMediaOnly`, SEC-041).
  bool get pinnedMediaOnly;

  /// The refusal widget for a node of [scope] that needs device API [api]
  /// when the plugin may not use it (SEC-080, X1.1), reported (PLX-5400);
  /// null when it may.
  Widget? deviceRefusal(BuildContext context, RenderScope scope, String api);

  /// The SVG asset [asset] for a node of [scope] (CMP-031); null when the
  /// asset is not an SVG.
  PluxVectorSource? vector(RenderScope scope, String asset);

  /// Builds the fallback shown instead of a failed page or component of
  /// [plugin] (RT-020).
  Widget fallback(BuildContext context, PluxException error, String plugin);

  /// The host's native slot of [type], with the catalogue's declaration
  /// and the types its props may name; null when the host registers none
  /// or the catalogue declares none (WGT-033, ADR-0041).
  ({PluxNativeSlot slot, NativeSlotDecl decl, Map<String, NamedType> types})?
  nativeSlot(RenderScope scope, String type);

  /// The package that provides widget [id], from its descriptor; null when
  /// the widget is the runtime's or unknown.
  String? missingPackage(int id);

  /// Whether this is the first time the missing package of widget [id] is
  /// reported: `PLX-4403` is reported once per widget type.
  bool firstMissingReport(int id);

  /// Whether this is the first time [key], a node's path and the problem,
  /// is reported: a prop value the platform cannot use (PLX-4002) is
  /// reported once, not at every build of the node.
  bool firstPlatformReport(String key);

  /// Whether this is the first time [error], the failure of an image's
  /// load, is reported: a failed image builds its error again on every
  /// build of its node, and a remote image that failed fails again with
  /// the same error (build log row 470).
  bool firstImageFailure(Object error);
}

/// Reports a problem with a node's path (RT-020).
typedef NodeReporter = void Function(
  PluxException error, {
  required String path,
});

/// Everything the nodes of one page, component instance or template item
/// render with.
final class RenderScope {
  /// Creates a scope.
  RenderScope({
    required this.release,
    required this.plugin,
    required this.app,
    required this.pluginKey,
    required this.section,
    required this.resolver,
    required this.roots,
    required this.builders,
    required this.cache,
    required this.report,
    required this.services,
    required this.path,
    this.state,
    this.fills,
    this.parent,
    this.actions,
    this.componentState,
    this.emitEvent,
    this.formAlias,
    this.animations,
    this.localeChain = const [],
  });

  /// The release rendered.
  final ActiveRelease release;

  /// The node widgets made in this scope, by node index. A node that builds
  /// again returns the very widgets it returned for its children before, so
  /// a child builds again only for what it reads itself, or when its scope
  /// changes (RT-012, ADR-0119).
  final Map<int, Widget> nodeWidgets = {};

  /// The bundle whose shared sections [section] reads: the plugin's, or
  /// the app's for an app-level component.
  final BundleView plugin;

  /// The app bundle.
  final BundleView app;

  /// The plugin key.
  final String pluginKey;

  /// The page or component section whose nodes this scope renders.
  final NodeSection section;

  /// Resolves the values of [section].
  final ValueResolver resolver;

  /// The PXL roots in scope, read when a binding is evaluated.
  final Map<String, Object?> Function() roots;

  /// Builders by permanent widget ID.
  final Map<int, NodeBuilder> builders;

  /// The section cache (RT-013).
  final SectionCache cache;

  /// Reports a problem.
  final NodeReporter report;

  /// Icons, images and fallbacks.
  final RenderServices services;

  /// The node path of the scope's root, for reports.
  final String path;

  /// The page's state, which bindings under `page` read.
  final PageInstance? state;

  /// For a component instance: the instance node's slot fills, rendered in
  /// [parent].
  final ({RenderScope scope, fbs.Node node})? fills;

  /// The enclosing scope.
  final RenderScope? parent;

  /// The engine the nodes' events start runs on (ADR-0039); null where
  /// actions do not run.
  final ActionHost? actions;

  /// The state of the component instance whose nodes this scope renders,
  /// which bindings under `component` read (STA-001).
  final PageInstance? componentState;

  /// Emits an event of the component whose nodes this scope renders
  /// (`emitEvent`, SCH-030): to the instance's handler, or for a
  /// component a `PluxView` shows, to its `onEvent`. Null outside a
  /// component.
  final void Function(String event, Object? payload)? emitEvent;

  /// The effective locale and its fallbacks, most specific first, for
  /// picking an asset's per-locale file (I18N-012); empty without a
  /// release's locales.
  final List<String> localeChain;

  /// The state path the `form` root reads below a `FormScope`, such as
  /// `page.signup`; null outside one. A binding's read of `form.<path>`
  /// subscribes to `<formAlias>.<path>`.
  final String? formAlias;

  /// The timelines of the page whose nodes this scope renders (ANI-002);
  /// null where there are none, such as in a component.
  final PluxAnimations? animations;

  /// A scope with [extra] roots, for a template item.
  RenderScope withRoots(Map<String, Object?> extra, String at) =>
      _derive(() => {...roots(), ...extra}, at, formAlias);

  /// The scope of a `FormScope` for the form [name] of the page or
  /// component: the `form` root is that form's state, read afresh with
  /// every evaluation (STA-020).
  RenderScope withForm(String name, String at) {
    final component = roots()['component'];
    final root = component is Map && component.containsKey(name)
        ? 'component'
        : 'page';
    Map<String, Object?> all() {
      final base = roots();
      final scope = base[root];
      return {...base, 'form': scope is Map ? scope[name] : null};
    }

    return _derive(all, at, '$root.$name');
  }

  RenderScope _derive(
    Map<String, Object?> Function() all,
    String at,
    String? alias,
  ) => RenderScope(
    release: release,
    plugin: plugin,
    app: app,
    pluginKey: pluginKey,
    section: section,
    resolver: ValueResolver(
      plugin: plugin,
      roots: all,
      token: resolver.token,
      translation: resolver.translation,
      translationAst: resolver.translationAst,
      localeContext: resolver.localeContext,
      translationFellBack: resolver.translationFellBack,
      onMessageError: resolver.onMessageError,
      limits: resolver.limits,
    ),
    roots: all,
    builders: builders,
    cache: cache,
    report: report,
    services: services,
    path: at,
    state: state,
    fills: fills,
    parent: parent,
    actions: actions,
    componentState: componentState,
    emitEvent: emitEvent,
    formAlias: alias,
    animations: animations,
    localeChain: localeChain,
  );

  /// The scope of the nearest [RenderScopeWidget].
  static RenderScope of(BuildContext context) {
    final w = context.dependOnInheritedWidgetOfExactType<RenderScopeWidget>();
    if (w == null) {
      throw StateError('a Plux node outside a Plux page');
    }
    return w.scope;
  }
}

/// Provides a [RenderScope] to the nodes below it.
final class RenderScopeWidget extends InheritedWidget {
  /// Provides [scope].
  const RenderScopeWidget({
    super.key,
    required this.scope,
    required super.child,
  });

  /// The scope.
  final RenderScope scope;

  @override
  bool updateShouldNotify(RenderScopeWidget old) =>
      !identical(old.scope, scope);
}
