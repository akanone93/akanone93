// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// The page renderer (ADR-0031): turns a page section of the active
/// release into widgets, one node per widget, with the page's parameters,
/// declared initial state, design tokens and translations as its bindings'
/// roots.
library;

import 'dart:async';
import 'dart:convert';

import 'package:flutter/cupertino.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show ProviderListenable;
import 'package:http/http.dart' as http;
import 'package:plux_flutter/src/actions/action_error.dart';
import 'package:plux_flutter/src/actions/engine.dart';
import 'package:plux_flutter/src/actions/graph.dart';
import 'package:plux_flutter/src/actions/handlers.dart';
import 'package:plux_flutter/src/actions/run.dart';
import 'package:plux_flutter/src/animation/registry.dart';
import 'package:plux_flutter/src/animation/timeline_spec.dart';
import 'package:plux_flutter/src/assets/assets.dart';
import 'package:plux_flutter/src/assets/icon_fonts.dart';
import 'package:plux_flutter/src/assets/image_providers.dart';
import 'package:plux_flutter/src/bundle/container.dart';
import 'package:plux_flutter/src/bundle/fbs/bundle_fbs_generated.dart' as fbs;
import 'package:plux_flutter/src/control/live_control.dart';
import 'package:plux_flutter/src/core/active_release.dart';
import 'package:plux_flutter/src/core/app_state.dart';
import 'package:plux_flutter/src/core/config.dart';
import 'package:plux_flutter/src/core/fallback.dart';
import 'package:plux_flutter/src/core/plux_view.dart' show pluxViewOf;
import 'package:plux_flutter/src/core/ussd_offer.dart';
import 'package:plux_flutter/src/data/client.dart' show DataCaller;
import 'package:plux_flutter/src/data/services.dart';
import 'package:plux_flutter/src/data/source.dart';
import 'package:plux_flutter/src/data/spec.dart';
import 'package:plux_flutter/src/device/guard.dart';
import 'package:plux_flutter/src/devtools_api/dev_page_state.dart';
import 'package:plux_flutter/src/devtools_api/dev_session.dart'
    show kPluxDevtools;
import 'package:plux_flutter/src/errors/plux_exception.dart';
import 'package:plux_flutter/src/experiments/experiment_service.dart';
import 'package:plux_flutter/src/forms/form_state.dart';
import 'package:plux_flutter/src/l10n/locale_controller.dart';
import 'package:plux_flutter/src/l10n/locale_host.dart';
import 'package:plux_flutter/src/mini/contained.dart';
import 'package:plux_flutter/src/native_catalogue/registration.dart';
import 'package:plux_flutter/src/navigation/guards.dart';
import 'package:plux_flutter/src/navigation/page_navigator.dart';
import 'package:plux_flutter/src/platform/platform_services.dart';
import 'package:plux_flutter/src/pxl/regex.dart';
import 'package:plux_flutter/src/pxl/types.dart';
import 'package:plux_flutter/src/pxl/vm.dart';
import 'package:plux_flutter/src/render/builders/animation.dart';
import 'package:plux_flutter/src/render/builders/builders.dart';
import 'package:plux_flutter/src/render/builders/calendar.dart';
import 'package:plux_flutter/src/render/builders/cupertino_more.dart';
import 'package:plux_flutter/src/render/builders/navigation.dart';
import 'package:plux_flutter/src/render/builders/scrolling.dart';
import 'package:plux_flutter/src/render/builders/secure.dart';
import 'package:plux_flutter/src/render/decoders.dart';
import 'package:plux_flutter/src/render/decoding.dart';
import 'package:plux_flutter/src/render/generated/render.g.dart';
import 'package:plux_flutter/src/render/node_context.dart';
import 'package:plux_flutter/src/render/page_actions.dart';
import 'package:plux_flutter/src/render/page_renderer.dart';
import 'package:plux_flutter/src/render/plux_node.dart';
import 'package:plux_flutter/src/render/scope.dart';
import 'package:plux_flutter/src/render/sections.dart';
import 'package:plux_flutter/src/render/theme.dart';
import 'package:plux_flutter/src/render/tokens.dart';
import 'package:plux_flutter/src/render/values.dart';
import 'package:plux_flutter/src/schema/limit_values.dart';
import 'package:plux_flutter/src/schema/limits.g.dart';
import 'package:plux_flutter/src/schema/registry.g.dart';
import 'package:plux_flutter/src/schema/registry_types.dart';
import 'package:plux_flutter/src/secure/secure_ui.dart';
import 'package:plux_flutter/src/state/access.dart';
import 'package:plux_flutter/src/state/persistence.dart';
import 'package:plux_flutter/src/state/providers.dart';
import 'package:plux_flutter/src/state/scope_state.dart';
import 'package:plux_flutter/src/sync/object_access.dart';
import 'package:plux_flutter/src/verify/manifest.dart';

/// The builders by permanent widget ID: generated ones and hand-written
/// ones (ADR-0031).
final Map<int, NodeBuilder> nodeBuilders = {
  ...generatedBuilders,
  ...manualBuilders,
  ...navigationBuilders,
  ...cupertinoMoreBuilders,
  ...secureBuilders,
  ...scrollingBuilders,
  ...animationBuilders,
  ...calendarBuilders,
};

/// Renders pages of the active release.
final class PluxRenderer implements PageRenderer, RenderServices {
  /// Creates a renderer. [report] receives every problem; [failure] those
  /// that count against a release's trial (SYN-006).
  PluxRenderer({
    required this.config,
    required this.report,
    required this.failure,
    required this.imageCacheDirectory,
    this.httpClient,
    this.objects,
    this.assets = AssetDevice.plain,
    this.actions,
    this.data,
    this.secureUi,
    ExperimentService? experiments,
    bool Function()? pinnedMedia,
    StatePersistence? statePersistence,
    VerifiedAssets? verified,
    this.devStateTap,
    this.devPages,
    this.replayStateTap,
    int? cacheEntries,
    int? cacheBytes,
  }) : builders = {
         ...nodeBuilders,
         for (final p in config.widgetPackages) ...p.builders,
       },
       experiments = experiments ?? ExperimentService.none(),
       _pinnedMedia = pinnedMedia ?? (() => false),
       statePersistence = statePersistence ?? StatePersistence.inMemory(),
       _verified = verified ?? VerifiedAssets(),
       cache = SectionCache(
         maxEntries:
             cacheEntries ?? PluxLimit.runtimeSectionCacheEntries.defaultValue,
         maxBytes:
             cacheBytes ?? PluxLimit.runtimeSectionCacheBytes.defaultValue,
       );

  /// The configuration.
  final PluxConfig config;

  @override
  final ExperimentService experiments;

  /// The builders by permanent widget ID: the runtime's, then those of
  /// the registered widget packages, which win on a clash.
  final Map<int, NodeBuilder> builders;

  final Set<int> _missingReported = {};

  @override
  String? missingPackage(int id) {
    if (_missingReported.contains(id)) return null;
    for (final d in widgetDescriptors) {
      if (d.id == id) {
        final package = d.package;
        return package;
      }
    }
    return null;
  }

  @override
  bool firstMissingReport(int id) => _missingReported.add(id);

  final Set<String> _platformReported = {};

  @override
  bool firstPlatformReport(String key) => _platformReported.add(key);

  final Expando<bool> _imageFailuresReported = Expando();

  @override
  bool firstImageFailure(Object error) {
    // An Expando holds no number, string, boolean or record; a load does
    // not fail with one, and one that did is reported each time.
    if (error is num || error is String || error is bool || error is Record) {
      return true;
    }
    if (_imageFailuresReported[error] ?? false) return false;
    _imageFailuresReported[error] = true;
    return true;
  }

  /// The remote images whose fetch failed (build log row 470); the runtime
  /// clears it when the network is back and when the app resumes.
  final RemoteImageFailures imageFailures = RemoteImageFailures();

  /// Creates the HTTP client images are fetched with; the platform's, or
  /// the configuration's, when null.
  final http.Client Function()? httpClient;

  /// Asks for on-demand asset files that are not public as this device
  /// (AST-005, DEP-041); null where the runtime is no device of its app, in
  /// a reconstruction, and only public files are fetched.
  final ObjectAccess? objects;

  /// Reports a problem.
  final void Function(PluxException error) report;

  /// The locale PXL's `format` group and message numbers and dates are
  /// formatted in; null until locale data is loaded (L4), which sets it once
  /// per locale. The pages built after it is set use it.
  PxlLocaleContext? localeContext;

  /// Records a failure attributed to Plux.
  final void Function(PluxException error) failure;

  /// Decoded page and component sections (RT-013).
  final SectionCache cache;

  /// Which file of an asset this device shows.
  final AssetDevice assets;

  /// Where remote images are cached on disk.
  final String imageCacheDirectory;

  /// What pages run their action graphs with (ADR-0039); without it,
  /// events report `PLX-4010` as in P3.
  final ActionServices? actions;

  /// What pages load data sources with (ADR-0048); without it, `data`
  /// reads nothing and the data actions fail.
  final DataServices? data;

  /// What secure pages and the secure widgets run on (ADR-0059): the
  /// screen protection, the inactivity lock and the biometric prompt.
  /// Without it secure pages are not protected and `BiometricButton` is
  /// disabled.
  final SecureUi? secureUi;

  /// The data a page of [plugin] sees (ADR-0048): its own sources from
  /// [page] (a page section's sources and strings), its plugin's and the
  /// app's, shared by the plugin's pages of [release].
  DataScope? dataScope(
    ActiveRelease release,
    String plugin,
    ({List<fbs.DataSource> sources, String Function(int) string})? page,
    Map<String, Object?> Function() roots,
    String route,
  ) {
    final services = data;
    if (services == null) return null;
    services.limits = release.limits;
    final limits = _pxlLimits(release.limits);
    final pl = view(release, plugin), app = view(release, '');
    final types = typesOf(release, plugin);
    final caller = DataCaller(
      pluginKey: plugin,
      domains:
          release.meta(plugin).capabilities?.networkDomains ?? const <String>[],
      route: route,
      digest: release.digestOf(plugin),
      language: () => localeContext?.locale.id ?? '',
    );
    List<DataSourceSpec> decode(
      List<fbs.DataSource> list,
      String Function(int) string,
      BundleView bundle,
    ) => [
      for (final d in list)
        DataSourceSpec.decode(
          d,
          strings: string,
          plugin: bundle,
          limits: limits,
          release: release.digest(bundle.bundle.key),
        ),
    ];
    try {
      final shared = [
        for (final s in [
          ...decode(pl.dataSources, pl.string, pl),
          ...decode(app.dataSources, app.string, app),
        ])
          services.shared(release, s, caller, types),
      ];
      final own = [
        if (page != null)
          for (final s in decode(page.sources, page.string, pl))
            DataSourceController(
              spec: s,
              context: services,
              caller: caller,
              types: types,
            ),
      ];
      return DataScope(
        services: services,
        own: own,
        shared: shared,
        roots: roots,
      );
    } on PluxException catch (e) {
      report(e);
      return null;
    } on FormatException catch (e) {
      report(
        PluxException(PluxErrorCode.bundleMalformed, 'data: ${e.message}'),
      );
      return null;
    }
  }

  /// Where session, persisted and secure state lives (STA-003).
  final StatePersistence statePersistence;

  /// Receives the changes of every scope's values while a dev session
  /// listens (DEV-020); null otherwise.
  final DevStateTap? devStateTap;

  /// Holds what a page shows from one hot-applied dev bundle to the next
  /// (DEV-010); null in a build without devtools.
  final DevPageState? devPages;

  /// Receives the changes of every scope's values for the session replay
  /// recorder (ANL-050).
  final DevStateTap? replayStateTap;

  final VerifiedAssets _verified;
  ImageDiskCache? _imageCache;
  http.Client? _client;

  final Expando<Map<String, BundleView>> _views = Expando();

  /// The bundle of plugin [key] (the app bundle for the empty key).
  BundleView view(ActiveRelease release, String key) => (_views[release] ??= {})
      .putIfAbsent(key, () => BundleView(release.bundle(key), release.gate));

  /// Releases the section cache, on memory pressure (RT-013).
  void memoryPressure() => cache.clear();

  @override
  Widget build(
    BuildContext context,
    ActiveRelease release,
    PageRef page,
    Map<String, Object?> params, {
    bool routed = false,
    void Function(Object? result)? onPop,
    void Function(String event, Object? payload)? onEvent,
  }) => PluxPageView(
    key: ValueKey((release.sequence, page.route)),
    renderer: this,
    release: release,
    page: page,
    params: params,
    routed: routed,
    onPop: onPop,
    onEvent: onEvent,
  );

  /// The state the runs of plugin [plugin] ('' for the app) reach
  /// (STA-001): the app's, the plugin's, the [page]'s or [component]'s,
  /// and each run's own variables; its change stream feeds state-watcher
  /// triggers (ACT-002).
  ScopeStateAccess stateAccessFor(
    ProviderContainer container,
    ActiveRelease release,
    String plugin, {
    PageInstance? page,
    PageInstance? component,
  }) => ScopeStateAccess(
    container: container,
    plugin: plugin,
    page: page,
    component: component,
    runModel: (entries) => scopeModel(
      release,
      plugin,
      StateScopeKind.run,
      entries,
      parents: {
        'app': appStateProvider,
        if (plugin.isNotEmpty) 'plugin': pluginStateProvider(plugin),
        'page': ?(page == null ? null : pageStateProvider(page)),
        'component': ?(component == null ? null : pageStateProvider(component)),
      },
    ),
  );

  /// An input resolver over [bundle] of [release], without tokens: for the
  /// runs of the app's and the plugins' triggers. A translation is looked
  /// up as a page looks it up (I18N-006): along the chain of the locale
  /// [locale] gives when the input is resolved, then the release's default
  /// locale, in [bundle]'s messages before the app's.
  Resolve resolverIn(
    ActiveRelease release,
    BundleView bundle, {
    PluxLocaleState Function()? locale,
  }) {
    final limits = _pxlLimits(release.limits);
    final app = view(release, '');
    return (v, roots) {
      final locales = locale?.call();
      final tags = [
        ...?locales?.chain,
        release.meta('').defaultLocale ?? '',
      ].where((t) => t.isNotEmpty);
      ({BundleView from, String tag})? find(UuidKey key) {
        for (final tag in tags) {
          for (final b in [bundle, app]) {
            if (b.message(tag, key) != null) return (from: b, tag: tag);
          }
        }
        return null;
      }

      return toPxl(
        ValueResolver(
          plugin: bundle,
          roots: () => roots,
          token: (_) => null,
          translation: (key) => switch (find(key)) {
            (:final from, :final tag) => from.message(tag, key),
            null => null,
          },
          translationAst: (key) => switch (find(key)) {
            (:final from, :final tag) => from.messageAst(tag, key),
            null => null,
          },
          localeContext: locales?.pxl ?? localeContext,
          onMessageError: (problem) =>
              report(PluxException(PluxErrorCode.messageFormatFailed, problem)),
          limits: limits,
        ).resolve(v, bundle.string),
      );
    };
  }

  /// The state model of a scope instance of plugin [plugin] ('' for the
  /// app) in [release] (STA-001): its [entries], decoded from [strings];
  /// computed entries read [parents], [extraRoots], evaluated again when
  /// [extraRootsChanged] notifies, and the data [sources].
  ScopeModel scopeModel(
    ActiveRelease release,
    String plugin,
    StateScopeKind kind,
    List<fbs.StateEntry>? entries, {
    StringTable? strings,
    Map<String, ProviderListenable<Map<String, Object?>>> parents = const {},
    Map<String, Object?> Function()? extraRoots,
    Listenable? extraRootsChanged,
    Map<String, ProviderListenable<Object?>> Function()? sources,
    List<fbs.Form>? forms,
    FormGraphRunner? runForm,
    FormTexts formTexts = const FormTexts(),
  }) {
    final bundle = view(release, plugin);
    final limits = _pxlLimits(release.limits);
    final literal = ValueResolver(
      plugin: bundle,
      roots: () => const {},
      token: (_) => null,
      translation: (_) => null,
      limits: limits,
    );
    final str = strings ?? bundle.string;
    final types = typesOf(release, plugin);
    Object? lit(fbs.Value? v) {
      try {
        return toPxl(literal.resolve(v, str));
      } on BindingError catch (e) {
        report(
          PluxException(
            PluxErrorCode.propValueInvalid,
            '${kind.name} state: ${e.message}',
          ),
        );
        return null;
      }
    }

    return ScopeModel(
      kind: kind,
      owner: plugin,
      decls: decodeState(
        entries,
        bundle: bundle,
        strings: str,
        types: types,
        literal: lit,
      ),
      forms: decodeForms(
        forms,
        bundle: bundle,
        strings: str,
        types: types,
        literal: lit,
        regex: limits.regex,
      ),
      runForm: runForm,
      formTexts: formTexts,
      types: types,
      evaluate: (program, roots) => ValueResolver(
        plugin: bundle,
        roots: () => roots,
        token: (_) => null,
        translation: (_) => null,
        limits: limits,
      ).evaluate(program),
      persistence: statePersistence,
      devTap: devStateTap,
      replayTap: replayStateTap,
      report: report,
      parents: parents,
      extraRoots: extraRoots,
      extraRootsChanged: extraRootsChanged,
      sources: sources,
    );
  }

  /// The registry's value types and enums, built once.
  late final Map<String, NamedType> registry = registryTypes();

  /// The named types the pages of plugin [plugin] may use: the registry's,
  /// the app's and the plugin's (SCH-010).
  Map<String, NamedType> typesOf(ActiveRelease release, String plugin) {
    final app = view(release, '');
    final pl = view(release, plugin);
    final all = {...registry, ...app.types, ...pl.types};
    app.resolveFields(all);
    pl.resolveFields(all);
    return all;
  }

  final Expando<(PluxUser?, Map<String, Object?>)> _users = Expando();

  /// PXL's `user` root (HST-011): each attribute the app's userContext
  /// declares, converted from the host's text to its declared type and
  /// null when absent, and `authenticated`, the auth delegate's answer,
  /// false without one (ADR-0040). An attribute the app does not declare,
  /// or whose text does not convert, is left out and reported once per
  /// user context with `PLX-4204`, by name only: values never reach a
  /// report (SEC-092).
  Map<String, Object?> userRoot(ActiveRelease release, PluxEnvironment? env) {
    final session = env?.application;
    final user = _pageUser(env);
    final memo = _users[release];
    final Map<String, Object?> attributes;
    if (memo != null && identical(memo.$1, user)) {
      attributes = memo.$2;
    } else {
      attributes = _userAttributes(release, user);
      _users[release] = (user, attributes);
    }
    return {
      ...attributes,
      'authenticated':
          (session?.signedIn ?? false) ||
          (env?.authDelegate?.isAuthenticated ?? false),
    };
  }

  final Expando<PluxUser> _sessionUsers = Expando();

  /// The user context of a page: that of the session with the application
  /// when someone is signed in there, else the host's.
  PluxUser? _pageUser(PluxEnvironment? env) {
    final session = env?.application;
    if (session == null || !session.signedIn) return env?.user;
    return _sessionUsers[session] ??= PluxUser(
      id: env?.user?.id ?? '',
      attributes: {
        ...?env?.user?.attributes,
        ...session.attributes,
        'role': ?session.role,
      },
    );
  }

  Map<String, Object?> _userAttributes(ActiveRelease release, PluxUser? user) {
    final out = <String, Object?>{};
    final problems = <String>[];
    final List<({String name, String type, bool sensitive})> declared;
    final Map<String, NamedType> types;
    try {
      declared = view(release, '').userContext;
      types = typesOf(release, '');
    } on Object catch (e) {
      report(PluxException(PluxErrorCode.bundleMalformed, 'user context: $e'));
      return out;
    }
    for (final d in declared) {
      final text = user?.attributes[d.name];
      if (text == null) {
        out[d.name] = null;
        continue;
      }
      try {
        out[d.name] = fromText(PxlType.parse(d.type, (n) => types[n]), text);
      } on FormatException {
        out[d.name] = null;
        problems.add('${d.name} is not a ${d.type}');
      }
    }
    for (final name in user?.attributes.keys ?? const <String>[]) {
      if (!declared.any((d) => d.name == name)) {
        problems.add('$name is not declared');
      }
    }
    if (problems.isNotEmpty) {
      report(
        PluxException(
          PluxErrorCode.userContextInvalid,
          'user context: ${problems.join('; ')}',
        ),
      );
    }
    return out;
  }

  final Expando<Map<String, Object?>> _flagDefaults = Expando();
  final Expando<Map<String, ExperimentDefault>> _experimentDefaults = Expando();

  /// The app's flags, PXL's `flags` root: each flag's value for this
  /// device from the control document in force, else its default in the
  /// app document (ABT-006). Read at the moment of use, so a new control
  /// document changes it without a release or a restart.
  Map<String, Object?> flagsRoot(ActiveRelease release) =>
      experiments.flags(_flagDefaults[release] ??= _defaultFlags(release));

  /// PXL's `experiment` root: the variant of each running experiment on
  /// this device and the values of its props, the control's for an
  /// experiment the control document does not name (ABT-002).
  Map<String, Object?> experimentRoot(ActiveRelease release) => experiments
      .root(_experimentDefaults[release] ??= _defaultExperiments(release));

  /// Whether dark values apply: the mode the host sets with
  /// `Plux.setThemeMode`; otherwise the host theme's under a host-based
  /// source, the [platform]'s brightness under the Plux theme (THM-002,
  /// ADR-0032).
  bool darkIn(PluxEnvironment env, ThemeData host, Brightness? platform) =>
      switch (env.themeMode) {
        ThemeMode.light => false,
        ThemeMode.dark => true,
        ThemeMode.system when config.themeSource == PluxThemeSource.plux =>
          platform == Brightness.dark,
        ThemeMode.system => host.brightness == Brightness.dark,
      };

  /// The app's theme over [host] for what Plux builds outside its pages,
  /// such as a shell's tab bar (THM-002, build log row 384), from the app
  /// bundle's tokens as a page resolves them. The last one per release is
  /// kept, so a rebuild with the same inputs resolves nothing.
  PluxTheme appTheme(
    ActiveRelease release, {
    required ThemeData host,
    required bool dark,
    required String? brand,
    required bool highContrast,
    required bool boldText,
  }) {
    final key = (
      host: host,
      dark: dark,
      brand: brand,
      highContrast: highContrast,
      boldText: boldText,
    );
    final have = _appThemes[release];
    if (have != null &&
        _sameTheme(have.key.host, host) &&
        have.key.dark == dark &&
        have.key.brand == brand &&
        have.key.highContrast == highContrast &&
        have.key.boldText == boldText) {
      return have.theme;
    }
    final app = view(release, '');
    final tokens = TokenReader(
      app: app,
      dark: dark,
      brand: brand,
      highContrast: highContrast,
    );
    final resolver = ValueResolver(
      plugin: app,
      roots: () => const {},
      token: (_) => null,
      translation: (_) => null,
      limits: _pxlLimits(release.limits),
    );
    final theme = PluxTheme.resolve(
      host: host,
      source: config.themeSource,
      dark: dark,
      boldText: boldText,
      tokens: (
        token: (path) => tokens.read(path, resolver),
        raw: (path) => tokens.raw(path, resolver),
        paths: app.tokenPaths,
      ),
    );
    _appThemes[release] = (key: key, theme: theme);
    return theme;
  }

  final Expando<
    ({
      ({
        ThemeData host,
        bool dark,
        String? brand,
        bool highContrast,
        bool boldText,
      })
      key,
      PluxTheme theme,
    })
  >
  _appThemes = Expando();

  /// The roots the computed entries of every scope read at the moment of
  /// use besides the scopes' own (STA-004): `flags`, `experiment`
  /// and `env`.
  /// `user`, which follows the host, is the parent [appUserRootProvider],
  /// so the entries reading it are evaluated again when it changes.
  Map<String, Object?> useRoots(ActiveRelease release) => {
    'flags': flagsRoot(release),
    'experiment': experimentRoot(release),
    'env': envRoot(release),
  };

  /// PXL's `env` root: the app variables' values in this runtime's
  /// environment (`PluxConfig.environment`), as the signed app bundle
  /// carries them (GOV-010, ADR-0061, build log row 364). A variable the
  /// environment gives no value is null; another environment's value is
  /// never used. Bundles carry no secret (DAT-003).
  Map<String, Object?> envRoot(ActiveRelease release) =>
      _envValues[release] ??= _environmentValues(release);

  final Expando<Map<String, Object?>> _envValues = Expando();

  Map<String, Object?> _environmentValues(ActiveRelease release) {
    final literal = _metaValues(release);
    final app = view(release, '');
    final strings = app.string;
    final environment = config.environment;
    final out = <String, Object?>{};
    for (final p in app.variables) {
      final name = strings(p.name);
      Object? value;
      for (final ev in p.environmentValues ?? const <fbs.EnvironmentValue>[]) {
        if (strings(ev.environment) != environment) continue;
        try {
          value = toPxl(literal.resolve(ev.value, strings));
        } on BindingError catch (e) {
          report(
            PluxException(
              PluxErrorCode.propValueInvalid,
              'variable $name: ${e.message}',
            ),
          );
        }
        break;
      }
      out[name] = value;
    }
    return Map.unmodifiable(out);
  }

  /// Resolves the literal values of the app bundle's meta section (a
  /// flag's default, an experiment prop's control value).
  ValueResolver _metaValues(ActiveRelease release) {
    final app = view(release, '');
    return ValueResolver(
      plugin: app,
      roots: () => const {},
      token: (_) => null,
      translation: (_) => null,
      limits: _pxlLimits(release.limits),
    );
  }

  Map<String, Object?> _defaultFlags(ActiveRelease release) {
    final literal = _metaValues(release);
    final strings = view(release, '').string;
    final out = <String, Object?>{};
    for (final f in release.meta('').flags ?? const <fbs.Flag>[]) {
      final name = f.name;
      if (name == null) continue;
      try {
        out[name] = toPxl(literal.resolve(f.$default, strings));
      } on BindingError catch (e) {
        report(
          PluxException(
            PluxErrorCode.propValueInvalid,
            'flag $name: ${e.message}',
          ),
        );
        out[name] = null;
      }
    }
    return out;
  }

  Map<String, ExperimentDefault> _defaultExperiments(ActiveRelease release) {
    final literal = _metaValues(release);
    final strings = view(release, '').string;
    final out = <String, ExperimentDefault>{};
    for (final e
        in release.meta('').experiments ?? const <fbs.ExperimentDefaults>[]) {
      final key = e.key, control = e.control;
      if (key == null || control == null) continue;
      final props = <String, Object?>{};
      final variants = <String, Map<String, Object?>>{};
      for (final p in e.props ?? const <fbs.ExperimentProp>[]) {
        final name = p.name;
        if (name == null) continue;
        final where = 'experiment $key.$name';
        _setProp(props, name, p.value, literal, strings, where);
        for (final v in p.variants ?? const <fbs.ExperimentVariantValue>[]) {
          final variant = v.variant;
          if (variant == null) continue;
          final arm = variants.putIfAbsent(variant, () => {});
          _setProp(arm, name, v.value, literal, strings, '$where ($variant)');
        }
      }
      out[key] = ExperimentDefault(
        key: key,
        control: control,
        props: props,
        variants: variants,
      );
    }
    return out;
  }

  /// Stores the literal [value] of an experiment prop under [name] in
  /// [into]; a value that does not resolve is reported and left out.
  void _setProp(
    Map<String, Object?> into,
    String name,
    fbs.Value? value,
    ValueResolver literal,
    StringTable strings,
    String where,
  ) {
    try {
      into[name] = toPxl(literal.resolve(value, strings));
    } on BindingError catch (err) {
      report(
        PluxException(PluxErrorCode.propValueInvalid, '$where: ${err.message}'),
      );
    }
  }

  /// Runs guard graph [guard] of [page] over the page's [params] (NAV-009,
  /// ADR-0040): its roots are the page's parameters and declared initial
  /// state, `device`, `user` and `flags`, and the `app` and `plugin` state
  /// [state] gives (B19 (a)); it may not navigate, and decides
  /// with the GuardResult it returns with `stop`. A guard that fails, or
  /// ends without a result, shows the fallback: guards fail closed. Pages
  /// with parameters that do not fit enter unguarded and show their error
  /// fallback, so nothing of them renders (NAV-007).
  @override
  Future<GuardOutcome> runGuard(
    ActiveRelease release,
    PageRef page,
    UuidKey guard,
    Map<String, Object?> params,
    PluxEnvironment? env, {
    Map<String, Object?> Function(String plugin)? state,
    String? locale,
  }) async {
    final services = actions;
    if (services == null) {
      return const GuardFallsBack('this runtime runs no action graphs');
    }
    final pluginView = view(release, page.plugin);
    final limits = _pxlLimits(release.limits);
    final ActionGraph graph;
    final Map<String, Object?>? roots;
    try {
      final g = pluginView.graph(guard);
      if (g == null) {
        return GuardFallsBack('its guard ${uuidString(guard)} is missing');
      }
      graph = decodeGraph(
        g,
        pluginView.string,
        (v, roots) => toPxl(
          ValueResolver(
            plugin: pluginView,
            roots: () => roots,
            token: (_) => null,
            translation: (_) => null,
            limits: limits,
          ).resolve(v, pluginView.string),
        ),
      );
      roots = _guardRoots(release, page, params, env, limits, state, locale);
    } on PluxException catch (e) {
      report(e);
      return GuardFallsBack(e.message);
    }
    if (roots == null) return const GuardAllows();
    final host = ActionHost(
      lease: release.hold,
      disabled: release.graphDisabled,
      context: StepContext(
        navigator: const _GuardNavigator(),
        emit: services.emit,
        nativeActions: services.nativeActions,
        reconstruction: services.reconstruction,
      ),
      limits: ActionLimits.of(release.limits),
      report: report,
      record: services.record,
      traces: services.traces,
      route: page.route,
      pluginKey: page.plugin,
    );
    final RunResult? result;
    try {
      result = await host.start(
        graph,
        roots: () => roots!,
        key: 'guard',
        path: '${page.plugin}/${page.pageKey}',
        trigger: RunTrigger.guard,
      );
    } finally {
      host.dispose();
    }
    if (result == null || result.outcome != RunOutcome.ok) {
      return GuardFallsBack(
        'its guard ${graph.id} failed: ${result?.error?.message ?? 'cancelled'}',
      );
    }
    return _guardOutcome(result.result);
  }

  /// The roots a guard of [page] reads, or null when [params] do not fit
  /// the page's declared parameters.
  Map<String, Object?>? _guardRoots(
    ActiveRelease release,
    PageRef page,
    Map<String, Object?> params,
    PluxEnvironment? env,
    PxlLimits limits,
    Map<String, Object?> Function(String plugin)? state,
    String? effective,
  ) {
    final p = fbs.Page(page.section.data);
    final strings = p.strings ?? const <String>[];
    String str(int i) => i >= 0 && i < strings.length
        ? strings[i]
        : throw PluxException(
            PluxErrorCode.bundleMalformed,
            'string $i is outside page ${page.route}',
          );
    final types = typesOf(release, page.plugin);
    final literal = ValueResolver(
      plugin: view(release, page.plugin),
      roots: () => const {},
      token: (_) => null,
      translation: (_) => null,
      limits: limits,
    );
    final typed = <String, Object?>{};
    final declared = <String>{};
    try {
      for (final d in p.params ?? const <fbs.Param>[]) {
        final name = str(d.name);
        declared.add(name);
        if (params.containsKey(name)) {
          typed[name] = fromJson(
            PxlType.parse(str(d.type), (n) => types[n]),
            fromHost(params[name]),
          );
        } else if (d.$default != null) {
          typed[name] = toPxl(literal.resolve(d.$default, str));
        } else if (d.$required) {
          return null;
        } else {
          typed[name] = null;
        }
      }
      if (params.keys.any((k) => !declared.contains(k))) return null;
      final pageState = {
        for (final e in p.state ?? const <fbs.StateEntry>[])
          if (e.computed == 0)
            str(e.name): toPxl(literal.resolve(e.$default, str)),
      };
      final dispatcher = PlatformDispatcher.instance;
      final view0 = dispatcher.views.isEmpty ? null : dispatcher.views.first;
      final locale = env?.locale ?? dispatcher.locale;
      return {
        ...?state?.call(page.plugin),
        'params': typed,
        'page': pageState,
        'device': deviceRoot(
          width: view0 == null
              ? 0
              : view0.physicalSize.width / view0.devicePixelRatio,
          locale: effective ?? locale.toLanguageTag(),
          textScale: dispatcher.textScaleFactor,
          dark: switch (env?.themeMode ?? ThemeMode.system) {
            ThemeMode.light => false,
            ThemeMode.dark => true,
            ThemeMode.system =>
              dispatcher.platformBrightness == Brightness.dark,
          },
          reduceMotion: dispatcher.accessibilityFeatures.disableAnimations,
          boldText: dispatcher.accessibilityFeatures.boldText,
          highContrast: dispatcher.accessibilityFeatures.highContrast,
          screenReader: dispatcher.accessibilityFeatures.accessibleNavigation,
          textDirection: directionOfLocale(locale),
        ),
        'user': userRoot(release, env),
        'flags': flagsRoot(release),
        'experiment': experimentRoot(release),
        'env': envRoot(release),
      };
    } on FormatException {
      return null;
    } on BindingError {
      return null;
    }
  }

  /// GuardDecision's members by their permanent value IDs: a registry
  /// enum's value is its ID (ADR-0031).
  static final Map<int, String> _decisions = {
    for (final e
        in enumDescriptors
            .firstWhere((e) => e.name == 'GuardDecision')
            .values
            .entries)
      e.value: e.key,
  };

  static GuardOutcome _guardOutcome(Object? v) {
    if (v is! Map<String, Object?>) {
      return const GuardFallsBack('its guard ended without a GuardResult');
    }
    final decision = v['decision'];
    switch (decision is int ? _decisions[decision] : decision) {
      case 'allow':
        return const GuardAllows();
      case 'fallback':
        return const GuardFallsBack();
      case 'redirect':
        final route = v['route'];
        if (route is! String || route.isEmpty) {
          return const GuardFallsBack('its guard redirects without a route');
        }
        final params = v['params'];
        return GuardRedirects(route, {
          if (params is Map<String, Object?>)
            for (final e in params.entries)
              if (e.value != null) e.key: '${e.value}',
        });
    }
    return const GuardFallsBack('its guard returned no decision');
  }

  @override
  ({PluxNativeSlot slot, NativeSlotDecl decl, Map<String, NamedType> types})?
  nativeSlot(RenderScope scope, String type) {
    final slot = config.nativeSlots[type];
    final decl = view(scope.release, '').nativeSlots[type];
    if (slot == null || decl == null) return null;
    return (slot: slot, decl: decl, types: typesOf(scope.release, ''));
  }

  /// The parameter names [page] declares.
  @override
  Set<String> paramNames(ActiveRelease release, PageRef page) {
    release.gate.check(page.section);
    final p = fbs.Page(page.section.data);
    final strings = p.strings ?? const <String>[];
    return {
      for (final d in p.params ?? const <fbs.Param>[])
        if (d.name < strings.length) strings[d.name],
    };
  }

  /// A redirect's or a deep link's text [params], converted by the
  /// parameter types of [page] into their JSON form, which entering the
  /// page accepts (ADR-0040); throws [FormatException] for a name the
  /// page does not declare or text that does not convert.
  @override
  Map<String, Object?> textParams(
    ActiveRelease release,
    PageRef page,
    Map<String, String> params, {
    bool json = false,
  }) {
    release.gate.check(page.section);
    final p = fbs.Page(page.section.data);
    final strings = p.strings ?? const <String>[];
    final types = typesOf(release, page.plugin);
    final declared = {
      for (final d in p.params ?? const <fbs.Param>[])
        if (d.name < strings.length && d.type < strings.length)
          strings[d.name]: strings[d.type],
    };
    Object? convert(String key, String value) {
      final type = PxlType.parse(
        declared[key] ??
            (throw FormatException('${page.route} has no parameter $key')),
        (n) => types[n],
      );
      // Text cannot carry a composite value; a dev command's is JSON
      // (build log row 434). jsonDecode throws a FormatException too.
      if (json && _composite.contains(type.kind)) {
        return fromJson(type, jsonDecode(value));
      }
      return fromText(type, value);
    }

    return {
      for (final MapEntry(:key, :value) in params.entries)
        key: toJson(convert(key, value)),
    };
  }

  /// The kinds whose values text cannot carry, written as JSON by a dev
  /// command's parameters.
  static const Set<PxlKind> _composite = {
    PxlKind.object,
    PxlKind.list,
    PxlKind.map,
    PxlKind.money,
  };

  /// A shell tab's label, evaluated over the app scope (NAV-006); null,
  /// reported, when it cannot be.
  String? shellLabel(
    ActiveRelease release,
    fbs.ShellTab tab,
    PluxEnvironment env, {
    PluxLocaleState? locale,
  }) {
    // A label may be a translation: looked up along the locale's chain, as
    // the app's trigger runs look them up (build log row 385). While the
    // locale's messages load there is nothing to look up yet, and no miss
    // to report: the label follows once they are in.
    if (locale?.loading ?? false) return null;
    try {
      final v =
          resolverIn(
            release,
            view(release, ''),
            locale: locale == null ? null : () => locale,
          )(tab.label, {
            'flags': flagsRoot(release),
            'user': userRoot(release, env),
            'env': envRoot(release),
          });
      return v is String ? v : null;
    } on BindingError catch (e) {
      report(
        PluxException(
          PluxErrorCode.propValueInvalid,
          'shell tab: ${e.message}',
        ),
      );
      return null;
    }
  }

  /// A shell tab's icon from the app's icon fonts (THM-005), or null.
  PluxIconSource? shellIcon(ActiveRelease release, fbs.ShellTab tab) {
    final v = _appValue(release, tab.icon, null);
    return decodeIconData(_AppDecoding(this, release), v);
  }

  Object? _appValue(ActiveRelease release, fbs.Value? v, PluxEnvironment? env) {
    final app = view(release, '');
    final limits = _pxlLimits(release.limits);
    try {
      return toPxl(
        ValueResolver(
          plugin: app,
          roots: () => {
            'flags': flagsRoot(release),
            'user': userRoot(release, env),
            'env': envRoot(release),
          },
          token: (_) => null,
          translation: (_) => null,
          limits: limits,
        ).resolve(v, app.string),
      );
    } on BindingError catch (e) {
      report(
        PluxException(
          PluxErrorCode.propValueInvalid,
          'shell tab: ${e.message}',
        ),
      );
      return null;
    }
  }

  /// An icon of the app bundle's icon fonts (THM-005).
  PluxIconSource? appIcon(ActiveRelease release, String name, String set) {
    final key = iconFontKey(set);
    final a = view(release, '').assetByKey(key);
    final hash = a == null ? null : hexEncode(a.hash ?? const []);
    final path = hash == null ? null : release.assetPath(hash);
    if (hash == null || path == null) {
      report(
        PluxException(
          PluxErrorCode.propValueInvalid,
          a == null
              ? 'the release has no $set icon font'
              : 'the $set icon font is not stored',
        ),
      );
      return null;
    }
    return PluxIconSource(iconFonts, hash, path, name);
  }

  // ── Services ──────────────────────────────────────────────────────────────

  /// The icon fonts loaded, shared by every page (THM-005).
  late final IconFonts iconFonts = IconFonts(_verified, report: report);

  /// Starts loading the icon fonts of the bundles a start shows first — the
  /// app's, the entry route's plugin's and each shell tab's — so that the
  /// first pages and the tab bar draw their icons with their first frames
  /// rather than after them (THM-005, NFR-002). The other plugins' fonts
  /// load when a page of theirs first needs one, which keeps a release of
  /// many plugins from holding every font (NFR-008). Sections above 64 KiB
  /// are checked off the UI isolate first, as a page's are (ADR-0029, L-6);
  /// a bundle or font that cannot be read is left to the page that needs
  /// it, which reports it.
  Future<void> preloadIconFonts(ActiveRelease release) async {
    final keys = <String>{''};
    try {
      final app = release.meta('');
      final routes = [
        app.entryRoute,
        for (final s in app.shells ?? const <fbs.Shell>[])
          for (final t in s.tabs ?? const <fbs.ShellTab>[]) t.initialRoute,
      ];
      for (final route in routes) {
        if (route == null || route.isEmpty) continue;
        if (release.page(route) case final page?) keys.add(page.plugin);
      }
    } on PluxException {
      // The pages report what cannot be read.
    }
    for (final key in keys) {
      try {
        final index = release
            .bundle(key)
            .container
            .ofKind(SectionKind.assetsIndex);
        await release.gate.prepare(index);
        final bundle = view(release, key);
        for (final a in bundle.assets) {
          if (!isIconFontKey(a.key ?? '')) continue;
          final hash = hexEncode(a.hash ?? const []);
          final path = release.assetPath(hash);
          if (path != null) unawaited(iconFonts.load(hash, path));
        }
      } on PluxException {
        // As above: the page that needs the bundle reports it.
      }
    }
  }

  /// Icons come from the font the bundle of the node indexes for the set,
  /// else the app bundle's (THM-005).
  @override
  PluxIconSource? icon(RenderScope scope, String name, String set) {
    final key = iconFontKey(set);
    final a = scope.plugin.assetByKey(key) ?? scope.app.assetByKey(key);
    final hash = a == null ? null : hexEncode(a.hash ?? const []);
    final path = hash == null ? null : scope.release.assetPath(hash);
    if (hash == null || path == null) {
      scope.report(
        PluxException(
          PluxErrorCode.propValueInvalid,
          a == null
              ? 'the release has no $set icon font'
              : 'the $set icon font is not stored',
        ),
        path: scope.path,
      );
      return null;
    }
    return PluxIconSource(iconFonts, hash, path, name);
  }

  @override
  ImageProvider<Object>? image(
    RenderScope scope, {
    String? asset,
    String? url,
  }) => asset != null
      ? _asset(scope, asset)
      : url == null
      ? null
      : url.startsWith(dynamicAssetScheme)
      ? _dynamicAsset(scope, url)
      : _remote(scope, url);

  /// The keys of the image assets each plugin's expressions may choose, by
  /// the plugin's meta (AST-004), read once per bundle.
  final Expando<Map<String, String>> _dynamicAssets = Expando();

  /// An image named by data, `asset:<key>` (AST-004, build log row 456):
  /// the asset its plugin lists under that key in `dynamicAssets`. Any other
  /// key shows the image's error state and is reported; it is never taken
  /// for a request and never reaches another asset of the release.
  ImageProvider<Object>? _dynamicAsset(RenderScope scope, String url) {
    final id = _listedAsset(scope, url);
    if (id != null) return _asset(scope, id);
    scope.report(
      PluxException(
        PluxErrorCode.propValueInvalid,
        'the image $url is not one of the assets the plugin lists in '
        'dynamicAssets',
      ),
      path: scope.path,
    );
    return null;
  }

  /// The ID of the asset `asset:<key>` names among those the plugin of
  /// [scope] lists in `dynamicAssets` (AST-004), or null.
  String? _listedAsset(RenderScope scope, String url) {
    final meta = scope.release.meta(scope.pluginKey);
    final listed = _dynamicAssets[meta] ??= {
      for (final d in meta.dynamicAssets ?? const <fbs.DynamicAsset>[])
        if (d.key case final key? when d.asset != null)
          key: uuidString(uuidOf(d.asset!)),
    };
    return listed[url.substring(dynamicAssetScheme.length)];
  }

  @override
  Future<String?> assetFile(RenderScope scope, String url) async {
    final id = url.startsWith(dynamicAssetScheme)
        ? _listedAsset(scope, url)
        : null;
    final a = id == null ? null : scope.plugin.asset(id) ?? scope.app.asset(id);
    if (a == null) {
      scope.report(
        PluxException(
          PluxErrorCode.propValueInvalid,
          'the media $url is not one of the assets the plugin lists in '
          'dynamicAssets',
        ),
        path: scope.path,
      );
      return null;
    }
    final files = preferredFiles(a, assets, locales: scope.localeChain);
    for (final hash in files) {
      final path =
          scope.release.assetPath(hash) ??
          (a.onDemand ? scope.release.onDemandPath(hash) : null);
      if (path != null) return _checked(scope, path, hash);
    }
    if (!a.onDemand || files.isEmpty) {
      scope.report(
        PluxException(
          PluxErrorCode.propValueInvalid,
          'the media $url has no file this device can play',
        ),
        path: scope.path,
      );
      return null;
    }
    try {
      final path = await _fetchOnDemand(scope, a, files.first);
      return await _checked(scope, path, files.first);
    } on PluxException {
      return null; // reported by _fetchOnDemand
    }
  }

  /// [path] once its file matches [hash] (once per process, off the UI
  /// isolate); null, reported, when it does not (SEC-052).
  Future<String?> _checked(RenderScope scope, String path, String hash) async {
    try {
      await _verified.checkFile(path, hash);
      return path;
    } on PluxException catch (e) {
      scope.report(e, path: scope.path);
      return null;
    }
  }

  /// Fetches the on-demand file [hash] of asset [a] for a node of [scope]
  /// (AST-005, ADR-0122); a failure is reported and rethrown.
  Future<String> _fetchOnDemand(RenderScope scope, fbs.Asset a, String hash) =>
      scope.release
          .fetchOnDemand(
            hash,
            fileSize(a, hash),
            endpoint: config.endpoint,
            client: _pinned,
            cap: config.diskQuota ?? PluxLimit.deviceDiskQuota.max,
            device: objects,
          )
          .catchError((Object e) {
            final error = e is PluxException
                ? e
                : PluxException(
                    PluxErrorCode.propValueInvalid,
                    'asset file $hash could not be fetched: ${e.runtimeType}',
                  );
            scope.report(error, path: scope.path);
            throw error;
          });

  @override
  PluxVectorSource? vector(RenderScope scope, String asset) {
    final a = scope.plugin.asset(asset) ?? scope.app.asset(asset);
    if (a?.mediaType != svgType) return null;
    for (final hash in preferredFiles(a!, assets)) {
      final path = scope.release.assetPath(hash);
      if (path != null) {
        return PluxVectorSource(PluxVectorLoader(path, hash, _verified));
      }
    }
    scope.report(
      PluxException(
        PluxErrorCode.propValueInvalid,
        'the SVG asset $asset has no vector_graphics file in the release',
      ),
      path: scope.path,
    );
    return const PluxVectorSource(null);
  }

  /// The stored file of an asset, the best this device can show that the
  /// release holds (AST-001). An SVG is no image: only `Image` shows one,
  /// from its `vector_graphics` form (CMP-031).
  ImageProvider<Object>? _asset(RenderScope scope, String id) {
    final a = scope.plugin.asset(id) ?? scope.app.asset(id);
    if (a?.mediaType == svgType) {
      scope.report(
        PluxException(
          PluxErrorCode.propValueInvalid,
          'the SVG asset $id can be shown by Image only',
        ),
        path: scope.path,
      );
      return null;
    }
    if (a != null) {
      final files = preferredFiles(a, assets, locales: scope.localeChain);
      for (final hash in files) {
        final path =
            scope.release.assetPath(hash) ??
            (a.onDemand ? scope.release.onDemandPath(hash) : null);
        if (path != null) return PluxAssetImage(path, hash, _verified);
      }
      // Delivered on demand (AST-005): fetched when the image first shows.
      if (a.onDemand && files.isNotEmpty) {
        return PluxOnDemandImage(
          files.first,
          () => _fetchOnDemand(scope, a, files.first),
          _verified,
        );
      }
    }
    scope.report(
      PluxException(
        PluxErrorCode.propValueInvalid,
        a == null
            ? 'asset $id is not in the release'
            : 'asset $id has no file this device can show',
      ),
      path: scope.path,
    );
    return null;
  }

  /// [url] as a [Uri] when it is HTTPS on a domain the plugin declares
  /// (SEC-080, AST-002); else null, reported (PLX-6030) as `what`.
  Uri? _allowed(RenderScope scope, String url, String what) {
    final uri = Uri.tryParse(url);
    final domains =
        scope.release.meta(scope.pluginKey).capabilities?.networkDomains ??
        const <String>[];
    if (uri == null ||
        uri.scheme != 'https' ||
        !domainAllowed(uri.host, domains)) {
      scope.report(
        PluxException(
          PluxErrorCode.outboundRequestBlocked,
          'the $what $url is not on an HTTPS domain the plugin declares',
        ),
        path: scope.path,
      );
      return null;
    }
    return uri;
  }

  final bool Function() _pinnedMedia;

  @override
  bool get pinnedMediaOnly => _pinnedMedia();

  @override
  Widget? deviceRefusal(BuildContext context, RenderScope scope, String api) {
    final error = actions?.deviceGuard?.refusal(scope.pluginKey, api);
    if (error == null) return null;
    scope.report(error, path: scope.path);
    return fallback(context, error, scope.pluginKey);
  }

  http.Client get _pinned =>
      _client ??= (httpClient ?? config.httpClient ?? platformHttpClient)();

  @override
  http.Client? remoteClient(RenderScope scope, String url) =>
      _allowed(scope, url, 'request') == null ? null : _pinned;

  /// A remote image: HTTPS, on a domain the plugin declares (SEC-080,
  /// AST-002), else blocked and reported (PLX-6030).
  ImageProvider<Object>? _remote(RenderScope scope, String url) {
    final uri = _allowed(scope, url, 'image');
    if (uri == null) return null;
    final limits = scope.release.limits;
    return PluxNetworkImage(
      uri,
      cache: _imageCache ??= ImageDiskCache(
        imageCacheDirectory,
        maxBytes: limits.valueOf(PluxLimit.runtimeImageDiskCacheBytes),
      ),
      client: _pinned,
      maxBytes: limits.valueOf(PluxLimit.runtimeImageSize),
      failures: imageFailures,
    );
  }

  @override
  Widget fallback(BuildContext context, PluxException error, String plugin) =>
      buildFallback(context, config, error, plugin: plugin);
}

/// One page on screen.
final class PluxPageView extends ConsumerStatefulWidget {
  /// Creates the page.
  const PluxPageView({
    super.key,
    required this.renderer,
    required this.release,
    required this.page,
    required this.params,
    this.routed = false,
    this.onPop,
    this.onEvent,
  });

  /// The renderer.
  final PluxRenderer renderer;

  /// The release rendered from.
  final ActiveRelease release;

  /// The page.
  final PageRef page;

  /// The route parameters, in the host's or the JSON form of their types.
  final Map<String, Object?> params;

  /// Whether the page owns its route, so that `pop` may pop it.
  final bool routed;

  /// Receives an embedded page's `pop` result, or null (ADR-0023).
  final void Function(Object? result)? onPop;

  /// Receives the events a shown component emits (SCH-030), with the
  /// payload in its JSON form, or null.
  final void Function(String event, Object? payload)? onEvent;

  @override
  ConsumerState<PluxPageView> createState() => _PluxPageViewState();
}

final class _PluxPageViewState extends ConsumerState<PluxPageView>
    with TickerProviderStateMixin {
  /// Whether the platform asks to reduce motion, as of the latest build
  /// (ANI-007).
  bool _reduceMotion = false;

  /// The page's timelines (ANI-002), or null when it has none.
  late final PluxAnimations? _animations = () {
    final page = _section.page;
    final id = page?.id;
    if (id == null) return null;
    final specs = <TimelineSpec>[];
    for (final t in _plugin.timelinesOf(uuidOf(id))) {
      try {
        specs.add(TimelineSpec.read(t, _plugin.string));
      } on PluxException catch (e) {
        _report(e, path: _path);
      }
    }
    if (specs.isEmpty) return null;
    return PluxAnimations(
      timelines: specs,
      vsync: this,
      reduceMotion: () => _reduceMotion,
    );
  }();

  late final BundleView _plugin = widget.renderer.view(
    widget.release,
    widget.page.plugin,
  );
  late final BundleView _app = widget.renderer.view(widget.release, '');

  /// Whether the view shows an exported component rather than a page
  /// (NAV-004, ADR-0023): its inputs are props, its state is `component`.
  late final bool _component =
      widget.page.section.kind == SectionKind.component;
  late final NodeSection _section = widget.renderer.cache.get(
    widget.page.section,
    () => _component
        ? NodeSection.component(widget.page.section)
        : NodeSection.page(widget.page.section),
  );
  late final PxlLimits _limits = _pxlLimits(widget.release.limits);
  late final Map<String, Object?> _params;
  late final PageInstance _instance;

  /// Why the page's parameters cannot be used (NAV-007), or null.
  PluxException? _paramError;

  /// The container of the page's providers.
  late final ProviderContainer _container;

  /// The state the page's runs reach and its watchers listen to (STA-001,
  /// ACT-002).
  late final ScopeStateAccess _state = widget.renderer.stateAccessFor(
    _container,
    widget.release,
    widget.page.plugin,
    page: _component ? null : _instance,
    component: _component ? _instance : null,
  );

  /// Emits an event of the component the view shows to the host's
  /// `PluxView.onEvent` (SCH-030), in its JSON form; an event the
  /// component does not declare is reported.
  void _emitToHost(String event, Object? payload) {
    final declared = [
      for (final e
          in _section.component?.events ?? const <fbs.ComponentEvent>[])
        _section.string(e.name),
    ];
    if (!declared.contains(event)) {
      widget.renderer.report(
        PluxException(
          PluxErrorCode.propValueInvalid,
          'component ${widget.page.route} declares no event $event',
          details: {'route': widget.page.route, 'plugin': widget.page.plugin},
        ),
      );
      return;
    }
    widget.onEvent?.call(event, toJson(payload));
  }

  /// The engine of the page's runs (ADR-0039).
  late final ActionHost? _actions = () {
    final services = widget.renderer.actions;
    if (services == null) return null;
    final result = _section.page?.result ?? 0;
    return ActionHost(
      lease: widget.release.hold,
      disabled: widget.release.graphDisabled,
      context: StepContext(
        services: {...services.services, PluxAnimations: ?_animations},
        navigator: PageNavigator(
          router: services.router,
          context: () => context,
          route: widget.page.route,
          routed: widget.routed,
          resultType: result == 0 ? null : _section.string(result),
          types: () => _types,
          onPop: widget.onPop,
        ),
        emit: services.emit,
        nativeActions: services.nativeActions,
        state: _state,
        flows: BundleFlows(
          own: widget.page.plugin,
          bundles: (key) {
            try {
              return widget.renderer.view(widget.release, key);
            } on PluxException {
              return null;
            }
          },
          roots: () => _roots(),
          resolve: _resolveIn,
        ),
        clock: services.clock,
        track: (name, props) => services.record(
          'custom',
          route: widget.page.route,
          pluginKey: widget.page.plugin,
          fields: {'name': name, 'props': props},
        ),
        sync: services.sync,
        data: _data,
        logout: services.logout,
        reconstruction: services.reconstruction,
        device: services.deviceGuard == null
            ? null
            : DeviceScope(
                plugin: widget.page.plugin,
                guard: services.deviceGuard!,
                secure: _section.page?.secure ?? false,
                context: () => mounted ? context : null,
                overlay: () => mounted
                    ? Overlay.maybeOf(
                        context,
                        rootOverlay: !PluxContained.of(context),
                      )
                    : null,
              ),
      ),
      limits: ActionLimits.of(widget.release.limits),
      report: widget.renderer.report,
      record: services.record,
      route: widget.page.route,
      pluginKey: widget.page.plugin,
      traces: services.traces,
      honoursParallel:
          widget.release
              .meta(widget.page.plugin)
              .requiredFeatures
              ?.contains('actions.concurrency.v1') ??
          false,
      presenter: (error) {
        if (!mounted) return;
        // Where the app can be dialled, the offer says it instead.
        if (error.kind == ActionErrorKind.network &&
            PluxUssdOffer.take(context)) {
          return;
        }
        final strings = ref.read(localeControllerProvider).strings;
        ScaffoldMessenger.maybeOf(context)?.showSnackBar(
          SnackBar(content: Text(fallbackMessage(error, strings))),
        );
      },
    );
  }();

  /// The page's triggers and lifecycle (ACT-002), on [_actions].
  late final PageActions? _pageActions = () {
    final host = _actions;
    final services = widget.renderer.actions;
    if (host == null || services == null) return null;
    return PageActions(
      host: host,
      page: _section.page,
      bundle: _plugin,
      path: _path,
      roots: () => _roots(),
      resolve: _resolveIn(_plugin),
      hub: services.triggers,
      clock: services.clock,
      watches: StateChangeWatches(_state),
      plugin: widget.page.plugin,
      sourceOf: (name) => _data?[name]?.spec.id,
      errorsAfter: (e) => services.ownerErrors(widget.page.plugin, e),
    );
  }();

  /// The resolver of the latest build, for runs that triggers start
  /// outside a build.
  ValueResolver? _resolver;

  /// An input resolver over [bundle], with the latest build's tokens and
  /// translations.
  Resolve _resolveIn(BundleView bundle) => (v, roots) {
    final r = _resolver;
    return toPxl(
      ValueResolver(
        plugin: bundle,
        roots: () => roots,
        token: r?.token ?? (_) => null,
        translation: r?.translation ?? (_) => null,
        limits: _limits,
      ).resolve(v, bundle.string),
    );
  };

  String get _path => '${widget.page.plugin}/${widget.page.pageKey}';

  /// Runs a form's asynchronous validator graph on the page's engine,
  /// debounced with restart semantics (STA-020, ADR-0047).
  Future<RunResult?> _runForm(
    fbs.Uuid graph,
    Object? value,
    String key,
    Duration debounce,
  ) async {
    final host = _actions;
    if (host == null || host.disposed) return null;
    final g = host.graph(graph, _plugin, _path, _resolveIn(_plugin));
    if (g == null) return null;
    return host.start(
      g,
      roots: () => _roots(),
      key: key,
      path: _path,
      event: value,
      policy: RunPolicy(ConcurrencyPolicy.debounce, debounce),
    );
  }

  /// The roots of the latest build, for data parameters and transforms and
  /// for runs that triggers start outside a build.
  Map<String, Object?> Function() _roots = () => const {};

  /// The page's state, once the page has been built.
  PageStateNotifier? _pageState;

  /// The page's `device` root (Appendix E.2), which its bindings, its
  /// computed entries and its components' read: set by each build before
  /// the page's state is read, it keeps its map while the values are the
  /// same and notifies when they change (build log row 436).
  final ValueNotifier<Map<String, Object?>> _device = ValueNotifier(const {});

  /// The page's data (ADR-0048).
  late final DataScope? _data = () {
    final page = _section.page;
    final scope = widget.renderer.dataScope(
      widget.release,
      widget.page.plugin,
      page == null
          ? null
          : (
              sources: page.dataSources ?? const <fbs.DataSource>[],
              string: _section.string,
            ),
      () => _roots(),
      widget.page.route,
    );
    return scope;
  }();

  void _report(PluxException e, {required String path}) {
    // A failed node counts against the release's trial, which reports it.
    if (e.code == PluxErrorCode.nodeBuildFailed) {
      widget.renderer.failure(e);
    } else {
      widget.renderer.report(e);
    }
  }

  @override
  void initState() {
    super.initState();
    _container = ProviderScope.containerOf(context, listen: false);
    final limits = widget.release.limits;
    widget.renderer.cache.resize(
      maxEntries: limits.valueOf(PluxLimit.runtimeSectionCacheEntries),
      maxBytes: limits.valueOf(PluxLimit.runtimeSectionCacheBytes),
    );
    final literal = ValueResolver(
      plugin: _plugin,
      roots: () => const {},
      token: (_) => null,
      translation: (_) => null,
      limits: _limits,
    );
    Object? read(ValueResolver r, fbs.Value? v, StringTable strings) {
      try {
        return toPxl(r.resolve(v, strings));
      } on BindingError catch (e) {
        _report(
          PluxException(PluxErrorCode.propValueInvalid, '$_path: ${e.message}'),
          path: _path,
        );
        return null;
      }
    }

    final page = _section.page;
    final component = _section.component;
    _params = {};
    // Parameters are checked on entry (NAV-007), and a component view's
    // props like them (ADR-0023): one missing, unknown or of the wrong type
    // shows the error fallback instead of the page.
    final problems = <String>[];
    final declared = <String>{};
    final params = page?.params ?? component?.props ?? const <fbs.Param>[];
    for (final p in params) {
      final name = _section.string(p.name);
      declared.add(name);
      if (widget.params.containsKey(name)) {
        try {
          _params[name] = _hostParam(
            _section.string(p.type),
            widget.params[name],
          );
        } on FormatException catch (e) {
          problems.add('$name: ${e.message}');
        }
      } else if (p.$default != null) {
        _params[name] = read(literal, p.$default, _section.string);
      } else if (p.$required || !_nullable(_section.string(p.type))) {
        // An absent parameter with no default can only be null, which a
        // non-nullable type does not allow: the page's bindings are typed
        // without it (build log row 375).
        problems.add('$name is missing');
      } else {
        _params[name] = null;
      }
    }
    for (final name in widget.params.keys) {
      if (!declared.contains(name)) {
        problems.add('$name is not a ${_component ? 'prop' : 'parameter'}');
      }
    }
    if (problems.isNotEmpty) {
      final what = _component ? 'component' : 'route';
      _paramError = PluxException(
        PluxErrorCode.routeParametersInvalid,
        '$what ${widget.page.route}: ${problems.join('; ')}',
        details: {'route': widget.page.route, 'plugin': widget.page.plugin},
      );
      widget.renderer.report(_paramError!);
    }
    final model = widget.renderer.scopeModel(
      widget.release,
      widget.page.plugin,
      _component ? StateScopeKind.component : StateScopeKind.page,
      page?.state ?? component?.state,
      strings: _section.string,
      parents: {
        'app': appStateProvider,
        'plugin': pluginStateProvider(widget.page.plugin),
        'user': appUserRootProvider,
      },
      // The roots the page's bindings read (build log row 436): its
      // data sources, watched as its nodes watch them, and the device.
      extraRoots: () => {
        ...widget.renderer.useRoots(widget.release),
        _component ? 'props' : 'params': _params,
        'data': _data?.root ?? const <String, Object?>{},
        'device': _device.value,
      },
      extraRootsChanged: _device,
      sources: () {
        final data = _data;
        if (data == null) return const {};
        return {
          for (final name in data.root.keys)
            name: dataSourceRevisionProvider(data[name]!),
        };
      },
      forms: page?.forms ?? component?.forms,
      runForm: _runForm,
      formTexts: FormTexts(
        reference: (v) {
          try {
            final text = _resolver?.resolve(v, _section.string);
            return text is String ? text : null;
          } on Object {
            return null;
          }
        },
        strings: () => ref.read(localeControllerProvider).strings,
      ),
    );
    final view = _view;
    _instance = PageInstance(
      const {},
      model: model,
      keep: view == null
          ? const {}
          : widget.renderer.devPages!.take(
              view,
              widget.release,
              widget.page.id,
              model,
            ),
    );
  }

  /// The view this page shows in, where a page a dev bundle replaces leaves
  /// its state for the next (DEV-010); null outside a dev build.
  late final Object? _view = kPluxDevtools && widget.renderer.devPages != null
      ? pluxViewOf(context)
      : null;

  @override
  void deactivate() {
    final view = _view;
    final state = pageStateProvider(_instance);
    if (view != null &&
        widget.renderer.devPages!.live &&
        _container.exists(state)) {
      widget.renderer.devPages!.leave(
        view,
        widget.release,
        widget.page.id,
        _instance.model!,
        _container.read(state),
      );
    }
    super.deactivate();
  }

  /// The types the page's values may have: the registry's, the app's and
  /// the plugin's.
  late final Map<String, NamedType> _types = () {
    final all = {...widget.renderer.registry, ..._app.types, ..._plugin.types};
    _app.resolveFields(all);
    _plugin.resolveFields(all);
    return all;
  }();

  /// Whether a parameter of the declared [type] may be null.
  bool _nullable(String type) => PxlType.parse(type, (n) => _types[n]).nullable;

  /// A route parameter in the host's or the literal form of its declared
  /// type (document-model.md §3), converted to its PXL value; throws
  /// [FormatException] when it does not fit the type.
  Object? _hostParam(String type, Object? value) =>
      fromJson(PxlType.parse(type, (n) => _types[n]), fromHost(value));

  bool _started = false;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final current = ModalRoute.of(context)?.isCurrent ?? true;
    if (!_started) {
      _started = true;
      if (_paramError == null) {
        // After the first frame, so the first runs read built roots.
        WidgetsBinding.instance.addPostFrameCallback((_) {
          if (!mounted) return;
          _animations?.autoplay();
          _pageActions?.start();
        });
      }
      return;
    }
    // The route's change reaches the page while the tree builds: onResume
    // and onLeave run after the frame, as onInit and onEnter do, so a step
    // that changes state or the environment (setThemeMode) never does so
    // mid-build. Callbacks run in the order they were added, and
    // routeCurrent runs a handler only on a change (build log row 450).
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) _pageActions?.routeCurrent(current);
    });
  }

  @override
  void dispose() {
    final page = _pageActions;
    if (page != null) {
      // The onDispose steps run on after the page and its state are gone, so
      // they see the page's values as they were last (ACT-002).
      // Once the runtime itself is closed, no step runs and nothing is left
      // to read.
      if (_pageState?.live ?? false) {
        final last = _roots();
        _roots = () => last;
      }
      page.dispose();
    } else {
      _actions?.dispose();
    }
    _data?.dispose();
    _device.dispose();
    _animations?.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final failed = _paramError;
    if (failed != null) {
      return widget.renderer.fallback(context, failed, widget.page.plugin);
    }
    final env = ref.watch(environmentProvider);
    // Flags and experiments are read when a node builds: a new control
    // document builds the page again (ABT-006).
    final control = ref.watch(liveControlProvider);
    // Only the parts of the MediaQuery the page reads: the keyboard's insets
    // and the system bars' padding change on every frame of their
    // animations and must not build the page (RT-012, NFR-003).
    final reduceMotion = MediaQuery.maybeDisableAnimationsOf(context) ?? false;
    _reduceMotion = reduceMotion;
    final locales = ref.watch(localeControllerProvider);
    final haveRelease = ref.watch(localeReleaseProvider) != null;
    // A locale set with Plux.setLocale or PluxConfig sets the direction; one
    // that follows the host leaves the host's direction in force.
    final ownDirection = haveRelease && env.locale != null;
    final locale =
        env.locale ??
        Localizations.maybeLocaleOf(context) ??
        (haveRelease ? locales.locale : const Locale('en'));
    final source = widget.renderer.config.themeSource;
    final host = Theme.of(context);
    final dark = widget.renderer.darkIn(
      env,
      host,
      MediaQuery.maybePlatformBrightnessOf(context),
    );
    final inputs = _PageInputs(
      env: env,
      control: control,
      locales: locales,
      haveRelease: haveRelease,
      locale: locale,
      host: host,
      dark: dark,
      width: MediaQuery.maybeWidthOf(context) ?? 0,
      textScaler: MediaQuery.maybeTextScalerOf(context) ?? TextScaler.noScaling,
      reduceMotion: reduceMotion,
      boldText: MediaQuery.maybeBoldTextOf(context) ?? false,
      highContrast: MediaQuery.maybeHighContrastOf(context) ?? false,
      screenReader: MediaQuery.maybeAccessibleNavigationOf(context) ?? false,
      direction: ownDirection
          ? locales.direction
          : Directionality.maybeOf(context) ?? TextDirection.ltr,
      route: ModalRoute.of(context),
    );
    final device = deviceRoot(
      width: inputs.width,
      locale: haveRelease ? locales.tag : locale.toLanguageTag(),
      textScale: inputs.textScaler.scale(1),
      dark: dark,
      reduceMotion: reduceMotion,
      boldText: inputs.boldText,
      highContrast: inputs.highContrast,
      screenReader: inputs.screenReader,
      textDirection: inputs.direction,
      calendar: locales.calendar,
    );
    // Before the page's state is read: its computed entries read the device
    // too, and those reading it are evaluated again after a build changed it.
    if (!sameValue(device, _device.value)) _device.value = device;
    // Keep the page's state alive while the page is shown.
    ref.listen(pageStateProvider(_instance), (_, _) {});
    _pageState = _container.read(pageStateProvider(_instance).notifier);
    // Not before the release's locale is decoded: a page never shows in the
    // wrong formats and is never built twice for it (I18N-005).
    if (haveRelease && locales.loading) return const SizedBox.shrink();
    // Built again with the same inputs — a route above it pushed or popped,
    // its navigator or shell rebuilt, a dependency it does not show — the
    // page returns the very widget it built, so none of its nodes builds
    // again; a node still rebuilds for the state it reads (RT-012).
    final previous = _built;
    if (previous != null && _builtFrom!.same(inputs)) return previous;
    Map<String, Object?> roots() => {
      _component ? 'props' : 'params': _params,
      // Through the container: a page that closes reads them once more, when
      // its `ref` may not be used any longer.
      _component ? 'component' : 'page': _container.read(
        pageStateProvider(_instance),
      ),
      'app': _container.read(appStateProvider),
      'plugin': _container.read(pluginStateProvider(widget.page.plugin)),
      'device': _device.value,
      // Read on every evaluation: user.authenticated is the host's answer
      // at that moment (ADR-0040).
      'user': widget.renderer.userRoot(widget.release, env),
      'flags': widget.renderer.flagsRoot(widget.release),
      'experiment': widget.renderer.experimentRoot(widget.release),
      'env': widget.renderer.envRoot(widget.release),
      'data': _data?.root ?? const <String, Object?>{},
    };
    _roots = roots;
    final tokens = TokenReader(
      app: _app,
      dark: dark,
      brand: env.brand,
      highContrast: inputs.highContrast,
    );
    final appResolver = ValueResolver(
      plugin: _app,
      roots: () => const {},
      token: (_) => null,
      translation: (_) => null,
      limits: _limits,
    );
    final theme = _themeFor(
      (
        host: host,
        source: source,
        dark: dark,
        brand: env.brand,
        highContrast: tokens.highContrast,
        boldText: inputs.boldText,
      ),
      tokens,
      appResolver,
    );
    final tags = [
      locale.toLanguageTag(),
      locale.languageCode,
      if (haveRelease) ...locales.chain,
      widget.release.meta('').defaultLocale ?? '',
    ];
    // The translations a locale further down the chain supplied for this
    // build; debug builds mark their text (I18N-006).
    final fellBack = <UuidKey>{};
    String? translation(UuidKey key) {
      for (final tag in tags) {
        if (tag.isEmpty) continue;
        // Plugin translations first, then the app's.
        final m = _plugin.message(tag, key) ?? _app.message(tag, key);
        if (m != null) {
          if (haveRelease && tag != tags.first && tag != locales.tag) {
            fellBack.add(key);
            // After the build: reporting must not rebuild what builds.
            final requested = locales.tag;
            final controller = ref.read(localeControllerProvider.notifier);
            scheduleMicrotask(() {
              if (mounted) {
                controller.missing(uuidString(key), requested, tag);
              }
            });
          }
          return m;
        }
      }
      return null;
    }

    List<int>? translationAst(UuidKey key) {
      for (final tag in tags) {
        if (tag.isEmpty) continue;
        if (_plugin.message(tag, key) != null ||
            _app.message(tag, key) != null) {
          return _plugin.messageAst(tag, key) ?? _app.messageAst(tag, key);
        }
      }
      return null;
    }

    final resolver = ValueResolver(
      plugin: _plugin,
      roots: roots,
      token: (path) => theme.role(path) ?? tokens.read(path, appResolver),
      translation: translation,
      translationAst: translationAst,
      localeContext: locales.pxl ?? widget.renderer.localeContext,
      translationFellBack: (key) => kDebugMode && fellBack.contains(key),
      onMessageError: (problem) => widget.renderer.report(
        PluxException(PluxErrorCode.messageFormatFailed, problem),
      ),
      limits: _limits,
    );
    _resolver = resolver;
    final scope = RenderScope(
      release: widget.release,
      plugin: _plugin,
      app: _app,
      pluginKey: widget.page.plugin,
      section: _section,
      resolver: resolver,
      roots: roots,
      builders: widget.renderer.builders,
      cache: widget.renderer.cache,
      report: _report,
      services: widget.renderer,
      path: _path,
      state: _instance,
      actions: _actions,
      componentState: _component ? _instance : null,
      emitEvent: _component ? _emitToHost : null,
      animations: _animations,
      localeChain: haveRelease ? locales.chain : const [],
    );
    final plugin = widget.page.plugin;
    Widget page = PluxBoundary(
      path: _path,
      fallback: (c, e) => widget.renderer.fallback(c, e, plugin),
      // One traversal group per page: focus order follows the nodes'
      // `focusOrder` (A11Y-006).
      child: FocusTraversalGroup(
        child: RenderScopeWidget(scope: scope, child: const PluxNode(0)),
      ),
    );
    final secureUi = widget.renderer.secureUi;
    if (secureUi != null) {
      // Pages marked secure, and every page when the setting says so, hold
      // the screen's protection while they show; a secure page also locks
      // after the idle time (SEC-091, SEC-093, SEC-094). Components are
      // parts of pages, so they never gate.
      if (!_component) {
        page = SecurePageGate(
          ui: secureUi,
          secure: _section.page?.secure ?? false,
          child: page,
        );
      }
      page = SecureUiScope(
        ui: secureUi,
        plugin: plugin,
        guard: widget.renderer.actions?.deviceGuard,
        services: widget.renderer.actions?.services ?? const {},
        child: page,
      );
    }
    // A page shown as a sheet or a dialog paints the surface of its app's
    // theme there, whose route draws none of the host's (THM-002,
    // PluxRouteSpec.ownSurface); a component is part of its page.
    if (!_component) {
      if (_routeSurface(inputs.route, theme.material) case (
        final color,
        final shape,
        final elevation,
        final handle,
      )) {
        if (handle != null) {
          // A sheet's drag handle sits on the surface the page paints, as
          // Material 3 draws it: centred in a 48 dp band above the content.
          // The route draws none of the host's, which would float above
          // this surface (build log row 393).
          page = Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              SizedBox(
                height: kMinInteractiveDimension,
                child: Center(
                  child: SizedBox.fromSize(
                    size: handle.size,
                    child: DecoratedBox(
                      decoration: BoxDecoration(
                        color: handle.color,
                        borderRadius: BorderRadius.circular(
                          handle.size.height / 2,
                        ),
                      ),
                    ),
                  ),
                ),
              ),
              Flexible(child: page),
            ],
          );
        }
        page = Material(
          color: color,
          shape: shape,
          elevation: elevation,
          clipBehavior: Clip.antiAlias,
          child: page,
        );
      } else {
        // A screen tells the system bars over it which icons read on its
        // theme, so a page without an app bar keeps a readable clock and
        // battery in dark and light mode; an app bar inside sets its own
        // over this (build log row 378).
        page = AnnotatedRegion<SystemUiOverlayStyle>(
          value: _systemBars(theme.material.brightness),
          child: page,
        );
      }
    }
    if (theme.cupertino case final cupertino?) {
      page = CupertinoTheme(data: cupertino, child: page);
    }
    _builtFrom = inputs;
    return _built = PluxLocaleHost(
      state: locales,
      ownDirection: ownDirection,
      child: Theme(data: theme.material, child: page),
    );
  }

  /// What the latest build read, and what it built (RT-012).
  _PageInputs? _builtFrom;
  Widget? _built;

  ({
    ThemeData host,
    PluxThemeSource source,
    bool dark,
    String? brand,
    bool highContrast,
    bool boldText,
  })?
  _themeKey;
  PluxTheme? _theme;

  /// The page's themes, rebuilt only when what they depend on changes.
  PluxTheme _themeFor(
    ({
      ThemeData host,
      PluxThemeSource source,
      bool dark,
      String? brand,
      bool highContrast,
      bool boldText,
    })
    key,
    TokenReader tokens,
    ValueResolver resolver,
  ) {
    final have = _theme;
    final old = _themeKey;
    if (have != null &&
        old != null &&
        _sameTheme(old.host, key.host) &&
        old.source == key.source &&
        old.dark == key.dark &&
        old.brand == key.brand &&
        old.highContrast == key.highContrast &&
        old.boldText == key.boldText) {
      return have;
    }
    _themeKey = key;
    return _theme = PluxTheme.resolve(
      host: key.host,
      source: key.source,
      dark: key.dark,
      boldText: key.boldText,
      tokens: (
        token: (path) => tokens.read(path, resolver),
        raw: (path) => tokens.raw(path, resolver),
        paths: _app.tokenPaths,
      ),
    );
  }
}

/// Whether host themes [a] and [b] are the same. `Theme.of` returns a
/// localized copy from a cache of five, so with more themes on screen — the
/// host's, a shell's, each page's — the same theme comes back as a new
/// object; comparing by identity alone resolved every theme again on every
/// tab switch and keyboard frame (RT-012).
bool _sameTheme(ThemeData a, ThemeData b) => identical(a, b) || a == b;

/// Everything a page's build reads besides its own fields: a build with the
/// same inputs as the one before builds the same widget (RT-012). Objects
/// that the runtime keeps while they are unchanged — the environment, the
/// live control, the locale state, the route — are compared by identity, the host theme by
/// value ([_sameTheme]).
final class _PageInputs {
  const _PageInputs({
    required this.env,
    required this.control,
    required this.locales,
    required this.haveRelease,
    required this.locale,
    required this.host,
    required this.dark,
    required this.width,
    required this.textScaler,
    required this.reduceMotion,
    required this.boldText,
    required this.highContrast,
    required this.screenReader,
    required this.direction,
    required this.route,
  });

  final PluxEnvironment env;
  final LiveControl control;
  final PluxLocaleState locales;
  final bool haveRelease;
  final Locale locale;
  final ThemeData host;
  final bool dark;
  final double width;
  final TextScaler textScaler;
  final bool reduceMotion;
  final bool boldText;
  final bool highContrast;
  final bool screenReader;
  final TextDirection direction;
  final ModalRoute<Object?>? route;

  /// Whether [o] would build the same page.
  bool same(_PageInputs o) =>
      identical(env, o.env) &&
      identical(control, o.control) &&
      identical(locales, o.locales) &&
      haveRelease == o.haveRelease &&
      locale == o.locale &&
      _sameTheme(host, o.host) &&
      dark == o.dark &&
      width == o.width &&
      textScaler == o.textScaler &&
      reduceMotion == o.reduceMotion &&
      boldText == o.boldText &&
      highContrast == o.highContrast &&
      screenReader == o.screenReader &&
      direction == o.direction &&
      identical(route, o.route);
}

PxlLimits _pxlLimits(Map<String, int> app) => PxlLimits(
  budget: app.valueOf(PluxLimit.pxlOperationBudget),
  stringLength: app.valueOf(PluxLimit.pxlStringLength),
  collectionSize: app.valueOf(PluxLimit.pxlCollectionSize),
  decimalDigits: app.valueOf(PluxLimit.pxlDecimalDigits),
  regex: RegexLimits(
    patternLength: app.valueOf(PluxLimit.pxlRegexPatternLength),
    programSize: app.valueOf(PluxLimit.pxlRegexProgramSize),
    repeat: app.valueOf(PluxLimit.pxlRegexRepeat),
  ),
);

/// The reading direction of [locale]'s language.
TextDirection directionOfLocale(Locale locale) =>
    const {
      'ar',
      'he',
      'fa',
      'ur',
      'ps',
      'sd',
      'ug',
      'yi',
      'dv',
    }.contains(locale.languageCode)
    ? TextDirection.rtl
    : TextDirection.ltr;

/// The surface a page paints in [route] when it is a sheet's or a dialog's,
/// from its app's theme [m] with Material 3's defaults, and the drag handle
/// it draws on a sheet whose app theme asks for one (`showDragHandle`) and
/// that can be dragged away; null elsewhere.
(Color, ShapeBorder, double, ({Color color, Size size})?)? _routeSurface(
  ModalRoute<Object?>? route,
  ThemeData m,
) {
  if (route is ModalBottomSheetRoute) {
    final t = m.bottomSheetTheme;
    return (
      t.modalBackgroundColor ??
          t.backgroundColor ??
          m.colorScheme.surfaceContainerLow,
      t.shape ??
          const RoundedRectangleBorder(
            borderRadius: BorderRadius.vertical(top: Radius.circular(28)),
          ),
      t.modalElevation ?? t.elevation ?? 1,
      route.enableDrag && (t.showDragHandle ?? false)
          ? (
              color: t.dragHandleColor ?? m.colorScheme.onSurfaceVariant,
              size: t.dragHandleSize ?? const Size(32, 4),
            )
          : null,
    );
  }
  if (route is DialogRoute) {
    final t = m.dialogTheme;
    return (
      t.backgroundColor ?? m.colorScheme.surfaceContainerHigh,
      t.shape ??
          const RoundedRectangleBorder(
            borderRadius: BorderRadius.all(Radius.circular(28)),
          ),
      t.elevation ?? 6,
      null,
    );
  }
  return null;
}

/// PXL's `device` root (Appendix E.2) for a window [width] logical pixels
/// wide. [locale] is the app's effective locale, a tag the release supports.
Map<String, Object?> deviceRoot({
  required double width,
  required String locale,
  required double textScale,
  required bool dark,
  bool reduceMotion = false,
  bool boldText = false,
  bool highContrast = false,
  bool screenReader = false,
  TextDirection textDirection = TextDirection.ltr,
  String calendar = 'gregorian',
}) => {
  'platform': defaultTargetPlatform == TargetPlatform.iOS ? 'ios' : 'android',
  'osVersion': '',
  'locale': locale,
  'textScale': textScale,
  'darkMode': dark,
  'sizeClass': width >= 840
      ? 'expanded'
      : width >= 600
      ? 'medium'
      : 'compact',
  // Attestation arrives in P6; until then no assurance is claimed.
  'assuranceLevel': 'AL0',
  // Platform accessibility settings (A11Y-007).
  'reduceMotion': reduceMotion,
  'boldText': boldText,
  'highContrast': highContrast,
  'screenReader': screenReader,
  'textDirection': textDirection == TextDirection.rtl ? 'rtl' : 'ltr',
  'calendar': calendar,
};

/// What a guard may navigate: nothing. A guard decides with the result it
/// returns; a redirect is one of its results (ADR-0040).
final class _GuardNavigator implements RunNavigator {
  const _GuardNavigator();

  static ActionError get _refused => const ActionError(
    ActionErrorKind.custom,
    PluxErrorCode.navigationRefused,
    'a guard decides with its result and cannot navigate',
  );

  @override
  Future<void> navigate(
    String route,
    Map<String, Object?> params,
    String mode,
    String? until,
  ) => Future.error(_refused);

  @override
  Future<Object?> present(
    String route,
    Map<String, Object?> params, {
    required bool sheet,
    required bool dismissible,
  }) => Future.error(_refused);

  @override
  void pop(Object? result) => throw _refused;

  @override
  void switchTab(String tab) => throw _refused;
}

/// Converts a value the host passed as a route parameter into the JSON
/// form of the document model's literals: [DateTime] as an ISO 8601
/// string, [Duration] as milliseconds and [Color] as `#RRGGBBAA`; strings,
/// numbers, booleans, lists and string-keyed maps as they are.
Object? fromHost(Object? v) => switch (v) {
  DateTime() => v.toIso8601String(),
  Duration() => v.inMilliseconds,
  Color() =>
    '#${(((v.toARGB32() & 0xffffff) << 8) | ((v.toARGB32() >> 24) & 0xff)).toRadixString(16).padLeft(8, '0').toUpperCase()}',
  List<Object?>() => [for (final x in v) fromHost(x)],
  Map<String, Object?>() => {
    for (final e in v.entries) e.key: fromHost(e.value),
  },
  _ => v,
};

/// Resolves the icons of shell tabs from the app bundle's fonts.
final class _AppDecoding implements Decoding {
  const _AppDecoding(this._renderer, this._release);

  final PluxRenderer _renderer;
  final ActiveRelease _release;

  @override
  TextDirection get textDirection => TextDirection.ltr;

  @override
  PluxIconSource? icon(String name, String set) =>
      _renderer.appIcon(_release, name, set);

  @override
  ImageProvider<Object>? image({String? asset, String? url}) => null;

  @override
  PluxVectorSource? vector(String asset) => null;
}

/// The system bars' style over a screen of [brightness]: a transparent
/// status bar with icons that read on it (light icons on a dark screen),
/// for Android, and the matching status bar brightness, for iOS.
SystemUiOverlayStyle _systemBars(Brightness brightness) {
  final dark = brightness == Brightness.dark;
  return SystemUiOverlayStyle(
    statusBarColor: const Color(0x00000000),
    statusBarIconBrightness: dark ? Brightness.light : Brightness.dark,
    statusBarBrightness: dark ? Brightness.dark : Brightness.light,
  );
}
