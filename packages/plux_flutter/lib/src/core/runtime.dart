// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// The runtime behind the `Plux` facade (ADR-0021): start-up per the
/// startup policy (SYN-003), the sync isolate, activation at safe points
/// (SYN-004), last known good (SYN-006), kill switches (RT-022) and the
/// typed sync events (SYN-013).
library;

import 'dart:async';
import 'dart:developer' as developer;
import 'dart:io';
import 'dart:math' as math;
import 'dart:ui' as ui;

import 'package:flutter/foundation.dart'
    show
        ValueListenable,
        defaultTargetPlatform,
        TargetPlatform,
        visibleForTesting;
import 'package:flutter/material.dart' show ThemeMode;
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:http/http.dart' as http;
import 'package:plux_flutter/src/actions/action_error.dart';
import 'package:plux_flutter/src/actions/clock.dart';
import 'package:plux_flutter/src/actions/engine.dart';
import 'package:plux_flutter/src/actions/send_sms.dart';
import 'package:plux_flutter/src/actions/trace.dart';
import 'package:plux_flutter/src/actions/triggers.dart';
import 'package:plux_flutter/src/assets/assets.dart';
import 'package:plux_flutter/src/assets/avif_probe.dart';
import 'package:plux_flutter/src/assets/fonts.dart';
import 'package:plux_flutter/src/assets/icon_fonts.dart';
import 'package:plux_flutter/src/assets/image_providers.dart';
import 'package:plux_flutter/src/bundle/fbs/bundle_fbs_generated.dart' as fbs;
import 'package:plux_flutter/src/control/control_poller.dart';
import 'package:plux_flutter/src/control/control_snapshot.dart';
import 'package:plux_flutter/src/control/live_control.dart';
import 'package:plux_flutter/src/core/active_release.dart';
import 'package:plux_flutter/src/core/app_state.dart';
import 'package:plux_flutter/src/core/confidential_bundles.dart';
import 'package:plux_flutter/src/core/config.dart';
import 'package:plux_flutter/src/core/fallback.dart';
import 'package:plux_flutter/src/core/features.dart';
import 'package:plux_flutter/src/core/host_events.dart';
import 'package:plux_flutter/src/core/plux.dart';
import 'package:plux_flutter/src/core/plux_view.dart';
import 'package:plux_flutter/src/core/trigger_sources.dart';
import 'package:plux_flutter/src/data/client.dart' show AuthSession;
import 'package:plux_flutter/src/data/live_config.dart' show ConfigSource;
import 'package:plux_flutter/src/data/mocks.dart';
import 'package:plux_flutter/src/data/services.dart';
import 'package:plux_flutter/src/data/worker.dart';
import 'package:plux_flutter/src/db/adapter.dart';
import 'package:plux_flutter/src/db/builtin_adapter.dart';
import 'package:plux_flutter/src/db/release_declarations.dart';
import 'package:plux_flutter/src/db/service.dart';
import 'package:plux_flutter/src/device/guard.dart';
import 'package:plux_flutter/src/device/services.dart';
import 'package:plux_flutter/src/devtools_api/dev_channel.dart';
import 'package:plux_flutter/src/devtools_api/dev_commands.dart';
import 'package:plux_flutter/src/devtools_api/dev_events.dart';
import 'package:plux_flutter/src/devtools_api/dev_kept.dart';
import 'package:plux_flutter/src/devtools_api/dev_overlay.dart';
import 'package:plux_flutter/src/devtools_api/dev_page_state.dart';
import 'package:plux_flutter/src/devtools_api/dev_pairing.dart';
import 'package:plux_flutter/src/devtools_api/dev_preview.dart';
import 'package:plux_flutter/src/devtools_api/dev_session.dart'
    show DevCommandHandler, DevEventSink, kPluxDevtools;
import 'package:plux_flutter/src/devtools_api/diagnostics.dart';
import 'package:plux_flutter/src/errors/plux_exception.dart';
import 'package:plux_flutter/src/experiments/experiment_service.dart';
import 'package:plux_flutter/src/experiments/targeting.dart';
import 'package:plux_flutter/src/experiments/targeting_facts.dart';
import 'package:plux_flutter/src/functions/engine.dart';
import 'package:plux_flutter/src/functions/invoke_function.dart';
import 'package:plux_flutter/src/l10n/locale_controller.dart'
    show localeControllerProvider;
import 'package:plux_flutter/src/native_catalogue/host.dart';
import 'package:plux_flutter/src/navigation/deep_links.dart';
import 'package:plux_flutter/src/navigation/delegate.dart';
import 'package:plux_flutter/src/navigation/guards.dart';
import 'package:plux_flutter/src/navigation/router.dart';
import 'package:plux_flutter/src/navigation/shell.dart';
import 'package:plux_flutter/src/platform/pinned_http.dart';
import 'package:plux_flutter/src/platform/platform_services.dart';
import 'package:plux_flutter/src/pxl/types.dart';
import 'package:plux_flutter/src/reconstruction/gate.dart';
import 'package:plux_flutter/src/reconstruction/reconstruction.dart';
import 'package:plux_flutter/src/reconstruction/server_only_client.dart';
import 'package:plux_flutter/src/render/owner_actions.dart';
import 'package:plux_flutter/src/render/page_renderer.dart';
import 'package:plux_flutter/src/render/renderer.dart';
import 'package:plux_flutter/src/replay/replay_recorder.dart';
import 'package:plux_flutter/src/runtime_info.dart';
import 'package:plux_flutter/src/schema/limit_values.dart';
import 'package:plux_flutter/src/schema/limits.g.dart';
import 'package:plux_flutter/src/sealed/application_security.dart';
import 'package:plux_flutter/src/sealed/application_session.dart';
import 'package:plux_flutter/src/secure/secure_ui.dart';
import 'package:plux_flutter/src/security/aead.dart';
import 'package:plux_flutter/src/security/app_approval.dart';
import 'package:plux_flutter/src/security/attestation.dart';
import 'package:plux_flutter/src/security/confirm_sheet.dart';
import 'package:plux_flutter/src/security/confirmation_sheet.dart';
import 'package:plux_flutter/src/security/content_authoriser.dart';
import 'package:plux_flutter/src/security/device_keys.dart';
import 'package:plux_flutter/src/security/key_wrap.dart';
import 'package:plux_flutter/src/security/pins.dart';
import 'package:plux_flutter/src/security/platform_aead.dart';
import 'package:plux_flutter/src/security/platform_attestation.dart';
import 'package:plux_flutter/src/security/rasp.dart';
import 'package:plux_flutter/src/security/record_cipher.dart';
import 'package:plux_flutter/src/security/sca.dart';
import 'package:plux_flutter/src/security/security_config.dart';
import 'package:plux_flutter/src/state/appearance.dart';
import 'package:plux_flutter/src/state/persistence.dart';
import 'package:plux_flutter/src/state/providers.dart';
import 'package:plux_flutter/src/state/scope_state.dart'
    show ScopeModel, sameValue;
import 'package:plux_flutter/src/store/baseline.dart';
import 'package:plux_flutter/src/store/control_store.dart';
import 'package:plux_flutter/src/store/kv_store.dart';
import 'package:plux_flutter/src/store/metadata_state.dart';
import 'package:plux_flutter/src/store/pointer.dart';
import 'package:plux_flutter/src/store/release_store.dart';
import 'package:plux_flutter/src/store/sealed_store.dart';
import 'package:plux_flutter/src/sync/api_client.dart';
import 'package:plux_flutter/src/sync/background_sync.dart';
import 'package:plux_flutter/src/sync/background_sync_entry.dart';
import 'package:plux_flutter/src/sync/control_sync.dart' show ControlOutcome;
import 'package:plux_flutter/src/sync/device_auth.dart';
import 'package:plux_flutter/src/sync/device_targeting.dart';
import 'package:plux_flutter/src/sync/metadata_sync.dart';
import 'package:plux_flutter/src/sync/object_access.dart';
import 'package:plux_flutter/src/sync/push_token.dart';
import 'package:plux_flutter/src/sync/sync_engine.dart';
import 'package:plux_flutter/src/sync/sync_event.dart';
import 'package:plux_flutter/src/sync/sync_lock.dart';
import 'package:plux_flutter/src/sync/sync_worker.dart';
import 'package:plux_flutter/src/telemetry/recorder.dart';
import 'package:plux_flutter/src/verify/bundle_verifier.dart';
import 'package:plux_flutter/src/verify/manifest.dart';

/// What `Plux.initialize` found (SYN-003).
final class PluxStartup {
  const PluxStartup._(this.sequence, this.error);

  /// The release pages render from, or null when there is none yet.
  final int? sequence;

  /// Why no release is available, when [sequence] is null.
  final PluxException? error;

  /// Whether Plux pages can render.
  bool get ready => sequence != null;

  @override
  String toString() => ready
      ? 'PluxStartup(ready, release $sequence)'
      : 'PluxStartup(no release: $error)';
}

/// Replaces platform services in tests; not part of the public API.
final class RuntimeOverrides {
  /// Creates overrides.
  const RuntimeOverrides({
    this.credentials,
    this.deviceKeys,
    this.attestation,
    this.baseline,
    this.healthyAfter = const Duration(seconds: 10),
    this.clock,
    this.random,
    this.secrets,
    this.configSecrets,
    this.encryptLocalStores,
    this.keyWrapper,
    this.aead,
    this.secure = const SecurePlatforms(),
    this.userAuthSigner,
    this.controlTimer,
    this.backgroundSync,
    this.syncLock,
    this.dataMocks = const {},
  });

  /// The data-source mocks a test starts with, by source key (DAT-080): the
  /// Plux Test harness and the render worker of visual diffs select them so
  /// that a screen shows its mocked state. They take effect only where mocks
  /// are allowed at all (kPluxDevtools: debug and dev builds), never in a
  /// release build.
  final Map<String, DataMockState> dataMocks;

  /// The platform scheduler of background sync (SYN-014); the platform's
  /// when null.
  final BackgroundSyncPlatform? backgroundSync;

  /// The process-wide sync lock shared with background sync (SYN-014); the
  /// platform's when null.
  final SyncLock? syncLock;

  /// Makes the timer of the foreground control checks (SYN-060); a timer of
  /// the root zone, every five minutes, when null.
  final PeriodicTimerFactory? controlTimer;

  /// Creates the credential store on the sync isolate.
  final CredentialStore Function()? credentials;

  /// Creates the device keys on the sync isolate; the platform's when null.
  final DeviceKeys Function()? deviceKeys;

  /// Creates the platform attestation on the sync isolate; the platform's
  /// when null.
  final Attestation Function()? attestation;

  /// Reads the baseline on the sync isolate.
  final BaselineReader? baseline;

  /// How long a page must render without failure before a launch counts as
  /// healthy (SYN-006).
  final Duration healthyAfter;

  /// The clock telemetry reads; the wall clock when null.
  final DateTime Function()? clock;

  /// Where telemetry sampling draws from; a new generator when null.
  final math.Random? random;

  /// The secure storage that keeps the state stores' keys; the platform's
  /// when null (plan p5 D6).
  final SecretStore Function()? secrets;

  /// Creates, on the sync isolate, the secret store that keeps the remote
  /// security configuration (SEC-182); the platform's when null.
  final SecretStore Function()? configSecrets;

  /// Whether the local stores are encrypted (SEC-073), instead of what the
  /// stored security configuration says.
  final bool? encryptLocalStores;

  /// The hardware key that wraps the stores' data keys; the platform's
  /// when null.
  final KeyWrapper Function()? keyWrapper;

  /// The AES-256-GCM of the encrypted stores and of confidential bundles
  /// (SEC-053, SEC-073); the platform's, else Dart's, when null.
  final Aead? aead;

  /// The platform calls of the secure UI (ADR-0059): the screen
  /// protection and the biometric prompt; the platform channel's by
  /// default.
  final SecurePlatforms secure;

  /// Creates the signer of the SCA key that asks the user (SEC-027); the
  /// platform's when null.
  final UserAuthSigner Function()? userAuthSigner;
}

/// The runtime.
final class PluxRuntime with WidgetsBindingObserver {
  PluxRuntime._(
    this.config,
    this.overrides,
    this.features,
    this._store,
    this._worker,
    this._limits,
    this._root,
    this.assets,
    this._httpClient,
    this._encrypt,
    this._sockets,
  ) {
    active.addListener(() => unawaited(_loadFonts(active.value)));
    active.addListener(() {
      if ((active.value, renderer) case (
        final release?,
        final PluxRenderer r,
      )) {
        unawaited(r.preloadIconFonts(release));
      }
    });
    active.addListener(() {
      final r = active.value;
      telemetry
        ..releaseSequence = r?.sequence ?? 0
        ..appSampling = r?.telemetrySampling ?? const {};
      // The pins of customer domains follow the active release (SEC-042).
      _dataWorker.pinDomains(r?.domainPins ?? const {});
    });
  }

  /// Creates the HTTP client of the data layer and of images, pinned to the
  /// Plux server (SEC-041).
  final http.Client Function() _httpClient;

  /// Chooses the pinned client of WebSocket streams (SEC-041); null when the
  /// host supplied its own client, which is then the host's to pin.
  final WebSocketClients? _sockets;

  /// Whether the local stores are encrypted with hardware-wrapped keys
  /// (`encryptLocalStores`, SEC-073). Read once at start: a configuration
  /// that tightens it applies, and migrates the stores, on the next launch.
  final bool _encrypt;

  /// Whether the stored security configuration, or [overrides], turns on
  /// the encryption of local stores. A configuration that cannot be read
  /// is the built-in `standard` profile's.
  static Future<bool> _encryptsStores(
    PluxConfig config,
    RuntimeOverrides overrides,
    SyncWorker worker,
  ) async {
    final forced = overrides.encryptLocalStores;
    if (forced != null) return forced;
    // The sync isolate has just read and checked the same document.
    if (overrides.secrets == null && overrides.configSecrets == null) {
      try {
        if (worker.startSettings case final settings?) {
          return settings.flag(SecuritySetting.encryptLocalStores);
        }
      } on StateError {
        // It could not: read here.
      }
    }
    final stored = await SecurityConfigStore(
      overrides.secrets?.call() ?? const PlatformSecretStore(),
      config.appId,
      config.environment,
    ).read();
    final settings = stored == null
        ? SecuritySettings.builtIn
        : SecuritySettings.fromDocument(
            stored.document,
            version: stored.version,
          );
    return settings.flag(SecuritySetting.encryptLocalStores);
  }

  /// Starts the runtime: opens the store, starts the sync isolate, imports
  /// the baseline when there is no release, counts the launch, and syncs
  /// per the startup policy.
  static Future<(PluxRuntime, PluxStartup)> start(
    PluxConfig config, {
    RuntimeOverrides overrides = const RuntimeOverrides(),
  }) async {
    final task = developer.TimelineTask()..start('plux.initialize');
    // Started first: an asset load costs a round trip to the platform, which
    // overlaps the awaits below instead of adding its own (QA-007).
    final reconstructing = config.reconstruction != null;
    final baseline = reconstructing ? null : config.baseline;
    final bundledRoot = _bundled(baseline, 'root.json');
    final bundledIndex = _bundled(
      overrides.baseline == null ? baseline : null,
      'baseline.json',
    );
    final bundledKeys = config.rootKeys.isNotEmpty || reconstructing
        ? null
        : (_bundledKeys(baseline)..ignore());
    try {
      // Refuses an unpinned release build before anything is started
      // (SEC-041); a host's own client is the host's to pin.
      final pinSet = config.httpClient == null
          ? pinSetFor(config.endpoint, config.pins)
          : null;
      final httpClient =
          config.httpClient ??
          PlatformHttpClients(config.endpoint, pinSet).create;
      // Reconstruction mode reaches the Plux server and nothing else
      // (SEC-142): the sync isolate makes no request in it, so only the
      // client of images and of the data layer is narrowed.
      final runtimeClient = reconstructing
          ? () => ServerOnlyClient(httpClient(), config.endpoint)
          : httpClient;
      final features = RuntimeFeatures(
        deviceFunctions: config.functionEngine != null,
      );
      final base =
          config.storageDirectory ??
          await _timed<String>(task, 'storage', platformStorageDirectory);
      // The AVIF answer an earlier launch kept (ADR-0027, Revision
      // 2026-12-09). Without one the probe allocates a platform decoder
      // (Android: an AV1 codec); it never throws, and runs beside the
      // store's opening instead of before the sync isolate starts (#278).
      final avif = keptDecodesAvif(base, avifEngine(config.hostBuild));
      final root = reconstructing
          ? _reconstructionRoot(base, config.reconstruction!.id)
          : '$base/${_safe(config.appId)}/${_safe(config.environment)}/${_safe(config.channel)}';
      if (reconstructing) _deleteRoot(root);
      Directory(root).createSync(recursive: true);
      // The pins a verified root gave an earlier sync hold from the first
      // connection on (SEC-041).
      if (pinSet != null) {
        MetadataSync.applyStoredPins(pinSet, MetadataStore(root).read());
      }
      final keys = bundledKeys == null
          ? config.rootKeys
          : await _timed(task, 'keys', () => bundledKeys);
      final store = ReleaseStore.open(root);
      final limits = VerifierLimits(
        maxDepth: PluxLimit.bundleVerifierDepth.defaultValue,
        maxVisits: PluxLimit.bundleVerifierTables.defaultValue,
      );
      final credentials = overrides.credentials ?? _platformCredentials(config);
      final assets = AssetDevice(
        pixelRatio:
            ui
                .PlatformDispatcher
                .instance
                .views
                .firstOrNull
                ?.devicePixelRatio ??
            3,
        avif: await _timed(task, 'avif', () => avif),
      );
      final (bundled, index) = await _timed(
        task,
        'root',
        () => (bundledRoot, bundledIndex).wait,
      );
      final worker = await _timed(
        task,
        'syncWorker',
        () => SyncWorker.start(
          SyncWorkerConfig(
            storeRoot: root,
            endpoint: config.endpoint,
            httpClient: httpClient,
            credentials: credentials,
            configSecrets: overrides.configSecrets ?? PlatformSecretStore.new,
            sessionSecrets: config.application?.session == null
                ? null
                : _sessionSecrets(overrides),
            deviceKeys: overrides.deviceKeys ?? PlatformDeviceKeys.new,
            attestation: overrides.attestation ?? _platformAttestation(config),
            parallelism: config.downloadParallelism,
            baseline: overrides.baseline,
            rootIsolateToken: RootIsolateToken.instance,
            sync: SyncConfig(
              appId: config.appId,
              environment: config.environment,
              channel: config.channel,
              keys: [for (final k in keys) k.toTrustedKey()],
              rootDocument: bundled,
              pins: pinSet,
              device: DeviceInfo(
                platform: Platform.operatingSystem,
                osVersion: deviceOsVersion(Platform.operatingSystemVersion),
                runtimeVersion: PluxRuntimeInfo.version,
                hostBuild: config.hostBuild,
              ),
              enrolSca: config.strongCustomerAuthentication,
              application: config.application,
              supportsFeature: features.supports,
              verifierLimits: limits,
              diskQuota: config.diskQuota ?? PluxLimit.deviceDiskQuota.max,
              assets: assets,
              locale: (config.locale ?? ui.PlatformDispatcher.instance.locale)
                  .toLanguageTag(),
            ),
          ),
          launch: !reconstructing,
          baselineAssets: overrides.baseline == null ? baseline : null,
          baselineIndex: index,
        ),
      );
      final encrypts = await _timed(
        task,
        'security',
        () => _encryptsStores(config, overrides, worker),
      );
      final rt = PluxRuntime._(
        config,
        overrides,
        features,
        store,
        worker,
        limits,
        root,
        assets,
        runtimeClient,
        encrypts,
        config.httpClient == null && config.webSocketClient == null
            ? WebSocketClients(
                serverHost: config.endpoint.scheme == 'https'
                    ? config.endpoint.host
                    : null,
                serverPins: pinSet?.pins,
              )
            : null,
      );
      await _timed(task, 'state', rt.statePersistence.load);
      final startup = await _timed(task, 'startup', () => rt._startup(task));
      WidgetsBinding.instance.addObserver(rt);
      rt._flushEvery = Zone.root.createPeriodicTimer(
        flushInterval,
        (_) => unawaited(rt._inForeground ? rt.flushTelemetry() : null),
      );
      if (!reconstructing) {
        final rootDocument = await bundledRoot;
        unawaited(
          rt._applyBackgroundSync(
            () => BackgroundSyncDescriptor(
              storeRoot: root,
              endpoint: config.endpoint,
              appId: config.appId,
              environment: config.environment,
              channel: config.channel,
              keys: [for (final k in keys) k.toTrustedKey()],
              rootDocument: rootDocument,
              pins: config.pins,
              hostBuild: config.hostBuild,
              parallelism: config.downloadParallelism,
              diskQuota: config.diskQuota ?? PluxLimit.deviceDiskQuota.max,
              credentialName:
                  'device.${_safe(config.appId)}.${_safe(config.environment)}'
                      .toLowerCase(),
              locale: (config.locale ?? ui.PlatformDispatcher.instance.locale)
                  .toLanguageTag(),
              pixelRatio: assets.pixelRatio,
              avif: assets.avif,
              cloudProjectNumber: config.playIntegrityCloudProjectNumber,
              enrolSca: config.strongCustomerAuthentication,
              deviceFunctions: config.functionEngine != null,
            ),
          ),
        );
      }
      return (rt, startup);
    } finally {
      task.finish();
    }
  }

  /// Runs [step] as the child span `plux.initialize.<name>` of [parent] on
  /// the timeline, so a device's timeline shows where `Plux.initialize`
  /// spends its time (NFR-001, RT-004).
  static Future<T> _timed<T>(
    developer.TimelineTask parent,
    String name,
    Future<T> Function() step,
  ) async {
    final span = developer.TimelineTask(parent: parent)
      ..start('plux.initialize.$name');
    try {
      return await step();
    } finally {
      span.finish();
    }
  }

  /// The configuration.
  final PluxConfig config;

  /// Whether the runtime shows a reconstruction release (SEC-142): it syncs
  /// nothing, records nothing and runs only the actions of
  /// [ReconstructionGate].
  bool get reconstructing => config.reconstruction != null;

  /// The moment the verified reconstruction describes; null outside
  /// reconstruction mode and until it has been verified.
  PluxReconstructionMoment? reconstructionMoment;

  /// Test overrides.
  final RuntimeOverrides overrides;

  /// What this runtime supports (BND-008).
  final RuntimeFeatures features;

  final ReleaseStore _store;
  final SyncWorker _worker;
  final VerifierLimits _limits;
  final String _root;

  /// The confidential bundles of the active release, opened once per
  /// launch off the UI isolate (SEC-053).
  /// The confidential bundles of the active release, opened once per
  /// launch off the UI isolate with the platform's AES-256-GCM (SEC-053).
  late final ConfidentialBundles _confidential = ConfidentialBundles(
    keys: (overrides.deviceKeys ?? PlatformDeviceKeys.new)(),
    appId: config.appId,
    environment: config.environment,
    aead: overrides.aead ?? platformAead,
  );

  /// Which file of each asset this device uses (ADR-0027 Revision).
  final AssetDevice assets;

  final VerifiedAssets _verified = VerifiedAssets();
  final Set<String> _fonts = {};
  final StreamController<SyncEvent> _events = StreamController.broadcast();

  /// Records telemetry (ANL-001, ADR-0034); the sync isolate buffers and
  /// sends what it keeps.
  late final TelemetryRecorder telemetry = TelemetryRecorder(
    // A reconstruction records nothing: viewing the past must not leave
    // events in the present (SEC-142).
    post: reconstructing
        ? (_) {}
        : (lines) => _worker.recordTelemetry(
            lines,
            limit(PluxLimit.telemetryBufferBytes),
          ),
    withdraw: reconstructing ? (_) {} : _worker.purgeTelemetry,
    consent: config.consent,
    hostSampling: config.telemetrySampling,
    random: overrides.random,
    clock: _clock,
  );

  /// Records structural session replays (ANL-050, ADR-0101): off unless the
  /// host consented to `replay` and the security profile allows it. A
  /// reconstruction records nothing (SEC-142).
  late final ReplayRecorder replay = ReplayRecorder(
    post: reconstructing
        ? (_) {}
        : (r) =>
              _worker.recordReplay(r, limit(PluxLimit.replayPerDevicePerDay)),
    withdraw: reconstructing ? () {} : _worker.purgeReplays,
    enabled: () =>
        !reconstructing &&
        settings.value.flag(SecuritySetting.allowSessionReplay),
    bounds: () => ReplayBounds(
      events: limit(PluxLimit.replayEventsPerReplay),
      bytes: limit(PluxLimit.replayBytesPerReplay),
      perDay: limit(PluxLimit.replayPerDevicePerDay),
    ),
    sampling: () {
      final host = config.telemetrySampling['replay'];
      final app = telemetry.appSampling['replay'];
      if (host == null && app == null) return null;
      return math.min(host ?? 1, app ?? 1).clamp(0, 1).toDouble();
    },
    consent: config.consent,
    random: overrides.random,
    clock: _clock,
  );

  /// Receives the changes of a scope's values for the replay recorder: the
  /// entries that changed, by name, without those tagged `sensitive`.
  void _replayState(
    ScopeModel model,
    Map<String, Object?> previous,
    Map<String, Object?> next,
  ) {
    if (!replay.recording) return;
    for (final k in next.keys) {
      if (sameValue(previous[k], next[k])) continue;
      replay.state(k, next[k], sensitive: model.byName[k]?.sensitive ?? false);
    }
  }

  /// How often buffered telemetry is sent while the app is in the
  /// foreground (ADR-0034).
  static const flushInterval = Duration(minutes: 15);

  /// How long the app may stay in the background before returning starts
  /// a new session.
  static const sessionTimeout = Duration(minutes: 30);

  DateTime Function() get _clock => overrides.clock ?? DateTime.now;
  Timer? _flushEvery;
  DateTime? _foregroundSince;
  DateTime? _backgroundSince;
  bool get _inForeground => _backgroundSince == null;

  /// The route of the page shown last, the source of the next
  /// `screen_view`.
  String lastRoute = '';

  /// The route of the page on screen, as far as the runtime knows: the
  /// page shown last, or the one it covered once it closes. An error from
  /// Flutter that names no node is reported with it (build log row 471).
  String routeOnScreen = '';

  /// A limit's value in the active app bundle (LIM-004), or its default.
  int limit(PluxLimit l) =>
      (active.value?.limits ?? const <String, int>{}).valueOf(l);

  /// Sends the buffered telemetry now. A failure keeps the events for the
  /// next attempt and is not reported: telemetry never adds to the
  /// problems it measures.
  Future<void> flushTelemetry() async {
    if (_disposed || reconstructing) return;
    try {
      await _worker.flushTelemetry(limit(PluxLimit.telemetryEventsPerRequest));
    } on Object catch (e) {
      developer.log('telemetry flush: $e', name: 'plux');
    }
  }

  void _startSession() {
    replay.releaseSequence = active.value?.sequence ?? 0;
    replay.start();
    final now = _clock();
    _foregroundSince = now;
    _backgroundSince = null;
    final view = ui.PlatformDispatcher.instance.views.firstOrNull;
    final size = view == null
        ? null
        : view.physicalSize / view.devicePixelRatio;
    telemetry.record(
      'session_start',
      fields: {
        'runtime_version': PluxRuntimeInfo.version,
        'host_build': config.hostBuild,
        'platform': Platform.operatingSystem,
        'os_version': deviceOsVersion(Platform.operatingSystemVersion),
        if (size != null)
          'device_class': size.shortestSide >= 600 ? 'tablet' : 'phone',
        if (telemetry.consent.analytics)
          'locale': ui.PlatformDispatcher.instance.locale.toLanguageTag(),
      },
    );
  }

  void _endStretch() {
    final since = _foregroundSince;
    if (since == null) return;
    replay.finish();
    _foregroundSince = null;
    telemetry.record(
      'session_end',
      fields: {'duration_ms': _clock().difference(since).inMilliseconds},
    );
  }

  /// The release pages render from; replaced only by activation or revert.
  final ValueNotifier<ActiveRelease?> active = ValueNotifier(null);

  /// The app's entry route in [active], following it: a dev bundle that
  /// changes it, or another release, changes it here.
  late final ValueListenable<String?> entryRoute = _EntryRoute(active);

  /// The shell and tab of [active] whose tab starts at [route], or null.
  ({String shell, String tab})? shellTabOf(String route) {
    final release = active.value;
    if (release == null) return null;
    for (final s in release.meta('').shells ?? const <fbs.Shell>[]) {
      for (final t in s.tabs ?? const <fbs.ShellTab>[]) {
        if (t.initialRoute == route) {
          return (shell: s.key ?? '', tab: t.key ?? '');
        }
      }
    }
    return null;
  }

  /// The latest sync event, for status displays.
  final ValueNotifier<SyncEvent?> lastEvent = ValueNotifier(null);

  /// The control document in force (SYN-060): the kill switches, and the
  /// mandatory update while one is pending. Pages and runs ask it as they
  /// decide, so a change applies without a restart.
  final ValueNotifier<LiveControl> control = ValueNotifier(LiveControl.none);
  late final ControlPoller _controlPoller = ControlPoller(
    check: checkControl,
    timer: overrides.controlTimer,
  );

  /// The control check running now, or null; a test awaits it so that a
  /// timer-fired check has finished before the next lifecycle change.
  @visibleForTesting
  Future<void>? get controlCheckInFlight => _controlPoller.running;
  final Set<PluxErrorCode> _reportedControl = {};
  int _updateReportedVersion = 0;
  bool _fulfilling = false;

  /// The security settings in force (SEC-182): the built-in defaults until
  /// the stored configuration has been read, then the verified remote
  /// configuration on top of them. Read-only; it changes when a sync
  /// applies a new configuration, so what shapes a running session can
  /// listen and apply at once.
  final ValueNotifier<SecuritySettings> settings = ValueNotifier(
    SecuritySettings.builtIn,
  );

  /// The assurance level of this device, 0 to 3 for `AL0` to `AL3`, as the
  /// server computed it and the latest token carried it (SEC-007). `AL0`
  /// until a token arrived, and again at once when the server refuses the
  /// device with `PLX-6002` or `PLX-6006`. Pages, routes and data sources
  /// that ask for more are refused; read-only. A security module's
  /// `degrade` response caps it ([limitAssurance]).
  final ValueNotifier<int> assurance = ValueNotifier(0);
  var _assuranceCeiling = 3;

  /// Caps the level at [ceiling] (0 to 3): the level falls to it at once
  /// and no later token lifts it higher (SEC-071).
  void limitAssurance(int ceiling) {
    _assuranceCeiling = ceiling;
    if (assurance.value > ceiling) assurance.value = ceiling;
  }

  /// What the attached security modules (SEC-070) can reach.
  late final PluxSecurityHost securityHost = RuntimeSecurityHost(
    settings: settings,
    assurance: assurance,
    record: (name, fields) {
      if (_disposed) return;
      telemetry.record(name, fields: fields);
      unawaited(flushTelemetry());
    },
    limit: (ceiling) {
      if (!_disposed) limitAssurance(ceiling);
    },
    reattest: _reattest,
  );

  Future<void> _reattest() async {
    if (_disposed) return;
    try {
      await _worker.reattest();
    } on Object catch (e) {
      developer.log('re-attestation: $e', name: 'plux');
    }
  }

  /// Attaches the app's security modules.
  void attachSecurity() {
    for (final m in config.securityModules) {
      m.attach(securityHost);
    }
  }

  /// Detaches them, before the runtime goes.
  void detachSecurity() {
    for (final m in config.securityModules) {
      m.detach();
    }
  }

  late final LazyDataWorker _dataWorker = LazyDataWorker(
    () => DataWorker.start(
      httpClient: _httpClient,
      rootIsolateToken: RootIsolateToken.instance,
      webSocketClient: config.webSocketClient,
      pinnedSockets: _sockets,
      cacheDirectory: '$_root/data',
      // The encrypted cache's key, kept like the secure state store's
      // (DAT-010, plan p5 D6).
      keys: SecretCacheKeys(_keySecrets, 'data-cache.$_keyId'),
      sealed: _encrypt,
    ),
  );

  /// The mock selection of a dev session (`DAT-080`, `DEV-031`), starting
  /// with a test's ([RuntimeOverrides.dataMocks]); only builds with
  /// `kPluxDevtools` give it to the data layer.
  late final MutableDataMocks dataMocks = MutableDataMocks()
    ..replaceAll(overrides.dataMocks);

  /// The clock a dev session fixes and advances (`DEV-031`).
  final FakeableActionClock devClock = FakeableActionClock();

  /// The clock the action engine runs on: the dev session's in builds with
  /// `kPluxDevtools`, the real one in every other.
  ActionClock get actionClock => kPluxDevtools ? devClock : const ActionClock();

  /// The locale, theme and text scale a dev session previews (`DEV-011`).
  final DevPreviewOverrides devPreview = DevPreviewOverrides();

  /// The data layer's services (ADR-0048): loads and failures of data
  /// sources become trigger events (ACT-002).
  late final DataServices _dataServices = DataServices(
    transport: _dataWorker,
    plainStore: _dataWorker.store(secure: false),
    secureStore: _dataWorker.store(secure: true),
    authDelegate: () => environment().authDelegate,
    environment: config.environment,
    record: telemetry.record,
    report: _report,
    mocks: kPluxDevtools ? dataMocks : const DataMocks(),
    events: DataTriggers(triggers),
    ioEvents: DataTriggers(triggers),
    streamTransport: _dataWorker,
    transferTransport: _dataWorker,
    outboxStore: _outboxStore,
    runtimeRoot: _root,
    downloadDirectory: '$_root/downloads',
    database: database,
    assurance: () => assurance.value,
    gateway: _worker,
    authoriser: _sca,
    contentAuthoriser: _content,
    functions: (plugin, name, input) =>
        loadFunction(_functions, plugin, name, input),
    allowDirect: () =>
        settings.value.flag(SecuritySetting.allowDirectDataSources),
    minimumTransport: _minimumTransport,
    disabled: (id) =>
        control.value.isOff(SwitchKind.dataSource, id, _targetingFacts),
    onUser: (user) async => await onApplicationUser?.call(user),
  );

  /// Told of each change of the session with the application (SEC-111);
  /// `Plux` shows it to pages and clears what the last user left.
  Future<void> Function(ApplicationUser user)? onApplicationUser;

  /// The session that the last run left.
  Future<ApplicationUser> applicationUser() async =>
      config.application?.session == null
      ? ApplicationUser.none
      : await _worker.applicationUser();

  /// The public half of the request key (SEC-110), or null.
  Future<EcPublicKey?> requestKey() async =>
      config.application?.requestKey ?? false
      ? await _worker.requestKey()
      : null;

  /// The weakest way of a data source's calls (SEC-033): the stricter of the
  /// host's and of the app's security settings. An unknown name counts as
  /// the strongest.
  PluxTransport _minimumTransport() {
    final own = config.application?.minimumTransport ?? PluxTransport.mapped;
    final set =
        PluxTransport.named(
          settings.value.choice(SecuritySetting.minimumTransport),
        ) ??
        PluxTransport.sealed;
    return set.index > own.index ? set : own;
  }

  /// Strong customer authentication (SEC-027, ADR-0056): challenge,
  /// confirmation sheet, the system prompt and the SCA key's signature. The
  /// sheet shows on the app's navigator when the step has no screen of its
  /// own.
  late final ScaService _sca = ScaService(
    challenges: _worker,
    keys: overrides.deviceKeys?.call() ?? const PlatformDeviceKeys(),
    signer: overrides.userAuthSigner?.call() ?? const PlatformDeviceKeys(),
    confirmer: const SheetTransactionConfirmer(),
    invocations: _worker,
    invocationConfirmer: const SheetInvocationConfirmer(),
    alias: scaKeyAlias(config.appId, config.environment),
    context: () => navigatorKey?.currentState?.overlay?.context,
  );

  /// The confirmation of a content of codes and values (SEC-028, ADR-0145),
  /// with the same key.
  late final ScaContentAuthoriser _content = ScaContentAuthoriser(
    challenges: _worker,
    keys: _sca.keys,
    signer: _sca.signer,
    confirmer: const SheetContentConfirmer(),
    alias: _sca.alias,
    context: _sca.context,
    locale: () => _container?.read(localeControllerProvider),
    limits: () {
      final limits = active.value?.limits ?? const <String, int>{};
      return (
        rows: limits.valueOf(PluxLimit.scaContentRows),
        bytes: limits.valueOf(PluxLimit.scaContentBytes),
      );
    },
    identity: config.confirmationIdentity,
  );

  /// The public key that signs what the user confirms, or null while the
  /// device has none. An application that checks confirmations itself
  /// registers it, with its own proof of who the person is; on Android with
  /// the certificates that prove it lies in the phone's secure hardware.
  Future<PluxConfirmationKey?> confirmationKey() =>
      _sca.keys.confirmationKey(_sca.alias);

  /// What the user started on a text channel and has to approve here
  /// (USSD-028).
  late final AppApprovalPrompt _approvals = AppApprovalPrompt(
    approvals: _worker,
    sca: _sca,
    userToken: AuthSession(() => environment().authDelegate).token,
    report: _report,
  );

  /// Looks for such an action as the app comes to the foreground, where the
  /// release names a code to dial: nobody starts one in any other app.
  void _checkApprovals() {
    if (reconstructing || _disposed || active.value?.ussd == null) return;
    unawaited(_approvals.check());
  }

  /// The host's user signed in or out, so that another person's actions may
  /// wait, or the same person's could not be asked for before.
  void authChanged() => _checkApprovals();

  /// Handles the notification that such an action waits; whether [payload] is
  /// one.
  bool _approvalPush(Map<String, Object?> payload) {
    if (_disposed || reconstructing || !isApprovalPush(payload, config.appId)) {
      return false;
    }
    unawaited(_approvals.check());
    return true;
  }

  /// The offline outbox's store: encrypted under a key of this
  /// installation kept by the platform's secure storage, like the secure
  /// state store's (DAT-020, plan p5 D6). Its size follows the active app
  /// bundle's `data.outboxBytes`.
  late final PluxKeyValueStore _outboxStore = () {
    final path = '$_root/data/outbox.pxk';
    final id = _keyId;
    final PluxKeyValueStore store = _encrypt
        ? SealedFileStore(
            path: path,
            name: 'data-outbox/$id',
            secrets: _keySecrets,
            keyName: 'dk-outbox.$id',
            maxBytes: PluxLimit.dataOutboxBytes.defaultValue,
            cipher: _cipher,
            legacySecrets: _secrets,
            legacyKeyName: 'data-outbox.$id',
            legacyLabel: 'data-outbox/$id',
          )
        : EncryptedFileStore(
            path: path,
            secrets: _secrets,
            keyName: 'data-outbox.$id',
            label: 'data-outbox/$id',
            maxBytes: PluxLimit.dataOutboxBytes.defaultValue,
          );
    active.addListener(() {
      _setMaxBytes(
        store,
        active.value?.limits[PluxLimit.dataOutboxBytes.key] ??
            PluxLimit.dataOutboxBytes.defaultValue,
      );
    });
    return store;
  }();

  static void _setMaxBytes(PluxKeyValueStore store, int bytes) {
    switch (store) {
      case SealedFileStore():
        store.maxBytes = bytes;
      case EncryptedFileStore():
        store.maxBytes = bytes;
      case PlainFileStore():
        store.maxBytes = bytes;
      default:
    }
  }

  /// The host says whether the network is available
  /// (`Plux.setNetworkAvailable`, decision D13): streams waiting to
  /// reconnect do so and the outbox replays when it is back.
  void setNetworkAvailable(bool available) {
    if (!reconstructing) _dataServices.setNetworkAvailable(available);
    if (available) _retryImages();
  }

  /// Lets the remote images that failed be fetched again when next shown
  /// (build log row 470).
  void _retryImages() {
    if (renderer case final PluxRenderer r) r.imageFailures.clear();
  }

  /// Ends the user's session (HST-010, the `logout` action): removes every
  /// cached response, so the next user never sees the previous user's
  /// data, then tells the host's auth delegate.
  Future<void> logout() async {
    _sca.clear();
    if (!reconstructing && active.value?.ussd != null) {
      unawaited(_approvals.signedOut());
    }
    await _dataServices.clearCache();
    environment().authDelegate?.onLogout();
  }

  /// Removes every cached response (HST-001, `Plux.wipeData`).
  Future<void> clearDataCache() => _dataServices.clearCache();

  /// The platform's secure storage, which keeps the installation keys of
  /// the secure state store and the data cache (plan p5 D6).
  late final SecretStore _secrets =
      overrides.secrets?.call() ?? const PlatformSecretStore();

  /// Where the data keys of the encrypted stores are kept (SEC-073): in
  /// [_secrets], wrapped by secure hardware, when the stores are encrypted;
  /// otherwise the platform's secret store itself.
  late final SecretStore _keySecrets = _encrypt
      ? HardwareWrappedSecretStore(
          _secrets,
          overrides.keyWrapper?.call() ?? const PlatformKeyWrapper(),
        )
      : _secrets;

  /// The cipher of the encrypted stores' records (ADR-0058).
  late final RecordCipher _cipher = RecordCipher(
    overrides.aead ?? platformAead,
  );

  /// The name part of this installation's keys.
  String get _keyId =>
      '${_safe(config.appId)}.${_safe(config.environment)}'.toLowerCase();

  /// Where session, persisted and secure state lives (STA-003): two
  /// stores under the runtime's directory; `persisted` is a plain file,
  /// `secure` is encrypted under its own key kept by the platform's secure
  /// storage (plan p5 D5, D6). A store that fails keeps its values in
  /// memory for the session.
  late final StatePersistence statePersistence = () {
    final id = _keyId;
    final PluxKeyValueStore persisted;
    final PluxKeyValueStore secure;
    if (_encrypt) {
      // Both stores keep their files, which a `standard` launch wrote plain
      // and encrypted, and migrate them in place (SEC-073).
      persisted = SealedFileStore(
        path: '$_root/plux-state/persisted.json',
        name: 'plux-state/persisted/$id',
        secrets: _keySecrets,
        keyName: 'dk-persisted.$id',
        maxBytes: PluxLimit.statePersistedBytes.defaultValue,
        cipher: _cipher,
        plainMigration: true,
      );
      secure = SealedFileStore(
        path: '$_root/plux-state/secure.pxk',
        name: 'plux-state/secure/$id',
        secrets: _keySecrets,
        keyName: 'dk-secure.$id',
        maxBytes: PluxLimit.stateSecureBytes.defaultValue,
        cipher: _cipher,
        legacySecrets: _secrets,
        legacyKeyName: 'state-secure.$id',
        legacyLabel: 'plux-state/secure/$id',
      );
    } else {
      persisted = PlainFileStore(
        path: '$_root/plux-state/persisted.json',
        maxBytes: PluxLimit.statePersistedBytes.defaultValue,
      );
      secure = EncryptedFileStore(
        path: '$_root/plux-state/secure.pxk',
        secrets: _secrets,
        keyName: 'state-secure.$id',
        label: 'plux-state/secure/$id',
        maxBytes: PluxLimit.stateSecureBytes.defaultValue,
      );
    }
    // The limits of the active app bundle (LIM-001).
    active.addListener(() {
      final limits = active.value?.limits ?? const <String, int>{};
      _setMaxBytes(persisted, limits.valueOf(PluxLimit.statePersistedBytes));
      _setMaxBytes(secure, limits.valueOf(PluxLimit.stateSecureBytes));
    });
    return StatePersistence(
      persisted: persisted,
      secure: secure,
      report: _report,
    );
  }();

  /// Where plugins' collections and key-value entries live (DB-001): the
  /// host's adapter, or the core's built-in store, whose file is sealed
  /// under a key of this installation like the secure state store's
  /// (ADR-0049).
  late final PluxDatabaseAdapter _dbAdapter =
      config.databaseAdapter ??
      BuiltInDatabaseAdapter(
        store: _encrypt
            ? SealedFileStore(
                path: '$_root/plux-db/kv.pxk',
                name: 'plux-db/kv/$_keyId',
                secrets: _keySecrets,
                keyName: 'dk-kv.$_keyId',
                maxBytes: PluxLimit.dbKvBytes.max * 4,
                cipher: _cipher,
                legacySecrets: _secrets,
                legacyKeyName: 'db-kv.$_keyId',
                legacyLabel: 'plux-db/kv/$_keyId',
              )
            : EncryptedFileStore(
                path: '$_root/plux-db/kv.pxk',
                secrets: _secrets,
                keyName: 'db-kv.$_keyId',
                label: 'plux-db/kv/$_keyId',
                maxBytes: PluxLimit.dbKvBytes.max * 4,
              ),
        encrypted: true,
        report: _report,
      );

  final Expando<ReleaseDbDeclarations> _dbDeclarations = Expando();

  /// The local database (DB-001): the layer under the database actions,
  /// `Plux.wipeData` and watched queries.
  late final PluxDatabase database = PluxDatabase(
    adapter: _dbAdapter,
    report: _report,
    declarations: () {
      final release = active.value;
      final r = renderer;
      if (release == null || r is! PluxRenderer) return null;
      return _dbDeclarations[release] ??= ReleaseDbDeclarations(release, r);
    },
  );

  /// Where `Plux.sendEvent` delivers host events (HST-013): the
  /// host-event triggers of the app, its plugins and the pages shown.
  late HostEventSink? hostEventSink = TypedHostEvents(
    release: () => active.value,
    types: (r) => switch (renderer) {
      final PluxRenderer p => p.typesOf(r, ''),
      _ => const {},
    },
    next: HostEventTriggers(triggers),
  );

  /// What secure pages and widgets run on (ADR-0059): the screen
  /// protection, the inactivity lock over [settings] and the biometric
  /// prompt, shared by every page.
  late final SecureUi secureUi = SecureUi(
    settings: settings,
    report: _report,
    platforms: overrides.secure,
    secretReceiver: config.application?.requestKey ?? false
        ? _worker.secretReceiver
        : null,
  );

  /// Evaluates feature flags and assigns experiment variants from the
  /// control document in force (ABT-002, ABT-006, ADR-0079).
  late final ExperimentService experiments = ExperimentService(
    snapshot: () => control.value.snapshot,
    consent: () => telemetry.consent.experiments,
    facts: _targetingFacts,
    userId: () => environment().user?.id,
    installId: _installId,
    persistence: statePersistence,
    record: (name, {fields = const {}}) =>
        telemetry.record(name, fields: fields),
    clock: _clock,
  );

  /// What targeting rules compare, read now.
  TargetingFacts _targetingFacts() {
    final dispatcher = ui.PlatformDispatcher.instance;
    final view = dispatcher.views.firstOrNull;
    return targetingFacts(
      hostBuild: config.hostBuild,
      channel: config.channel,
      os: defaultTargetPlatform == TargetPlatform.iOS ? 'ios' : 'android',
      locale: environment().locale ?? dispatcher.locale,
      width: view == null ? 0 : view.physicalSize.width / view.devicePixelRatio,
      user: environment().user,
    );
  }

  /// What rollouts may target this device by, besides what the sync isolate
  /// knows of the platform: the device class and locale facts and the user
  /// context, read now (REL-051). The sync isolate hashes the user's values.
  SyncContext _syncContext() {
    final facts = _targetingFacts();
    final user = environment().user;
    return SyncContext(
      deviceClass: facts['deviceClass'] as String? ?? '',
      locale: facts['locale'] as String? ?? '',
      region: facts['region'] as String? ?? '',
      userId: user?.id,
      userAttributes: user?.attributes ?? const {},
    );
  }

  /// The ID of this installation, made on first use and kept with the
  /// persisted state: the assignment subject of a device with no user ID.
  String _installId() {
    const key = 'plux.experiment/installation';
    final stored = statePersistence.read(Persistence.persisted, key)?.value;
    if (stored is String && stored.isNotEmpty) return stored;
    final id = newInstallId(math.Random.secure());
    statePersistence.write(Persistence.persisted, key, 'installation-1', id);
    return id;
  }

  /// Turns page sections into widgets (ADR-0031).
  late PageRenderer? renderer = PluxRenderer(
    config: config,
    report: _report,
    failure: (e) => unawaited(failure(e)),
    imageCacheDirectory: '$_root/images',
    httpClient: _httpClient,
    // The sync isolate holds the device's token. A reconstruction runs as
    // no device: it registers none and fetches public files only (SEC-142).
    objects: reconstructing ? null : _worker,
    statePersistence: statePersistence,
    experiments: experiments,
    assets: assets,
    verified: _verified,
    // No data layer in a reconstruction: no data source is reached
    // (SEC-142).
    data: reconstructing ? null : _dataServices,
    secureUi: secureUi,
    devStateTap: kPluxDevtools ? _devState : null,
    devPages: _devPages,
    replayStateTap: _replayState,
    pinnedMedia: () => settings.value.flag(SecuritySetting.pinnedMediaOnly),
    actions: ActionServices(
      router: router,
      emit: emitHostEvent,
      record: telemetry.record,
      nativeActions: HostActions(
        registered: config.nativeActions,
        declarations: natives,
      ),
      triggers: triggers,
      traces: traces,
      clock: actionClock,
      sync: () => unawaited(sync().then((_) {}, onError: (Object _) {})),
      logout: logout,
      services: {
        ...deviceServices(
          packages: config.devicePackages,
          openLink: handleDeepLink,
          biometrics: overrides.secure.biometrics,
        ),
        PluxDatabase: database,
        PluxAppearance: PluxAppearance(() => _container),
        FunctionRuntime: _functions,
        SmsRuntime: _sms,
        ScaService: _sca,
        ConfigSource: _worker,
      },
      deviceGuard: _deviceGuard,
      reconstruction: reconstructing ? const ReconstructionGate() : null,
    )..ownerErrors = _ownerErrors,
  );

  /// What `invokeFunction` steps run with (FN-020, FN-050 to FN-055): the
  /// plugin's grants and device module from the active release, the
  /// `deviceFunctions` setting, the delivered limits, the plugin's key-value
  /// namespace and the channel to the server.
  late final FunctionRuntime _functions = FunctionRuntime(
    resolve: _resolveFunction,
    deviceEnabled: () => settings.value.flag(SecuritySetting.deviceFunctions),
    limits: () => active.value?.limits ?? const <String, int>{},
    context: () => PluxFunctionContext(
      app: config.appId,
      environment: config.environment,
      assuranceLevel: 'AL${assurance.value}',
    ),
    kvSnapshot: (plugin) async => {
      for (final e in (await database.kvAll(plugin)).entries)
        if (e.value case final String v) e.key: v,
    },
    kvApply: (plugin, key, value) async {
      if (value == null) {
        await database.kvRemove(plugin, key);
      } else {
        await database.kvSet(plugin, key, value);
      }
    },
    engine: config.functionEngine,
    server: _worker,
    auth: AuthSession(() => environment().authDelegate),
  );

  /// What `sendSms` steps run with (CHN-027).
  late final SmsRuntime _sms = SmsRuntime(
    resolve: _resolveSms,
    locale: () =>
        (environment().locale ?? ui.PlatformDispatcher.instance.locale)
            .toLanguageTag(),
    server: _worker,
    auth: AuthSession(() => environment().authDelegate),
  );

  SmsTarget? _resolveSms(String plugin, String template) {
    final release = active.value;
    final r = renderer;
    if (release == null || r is! PluxRenderer) return null;
    final meta = release.meta(plugin);
    final found = (meta.smsTemplates ?? const <fbs.SmsTemplate>[])
        .where((t) => t.key == template)
        .firstOrNull;
    List<SmsParam>? params;
    if (found != null) {
      final strings = r.view(release, plugin);
      final types = r.typesOf(release, plugin);
      params = [
        for (final d in found.params ?? const <fbs.Param>[])
          SmsParam(
            strings.string(d.name),
            PxlType.parse(strings.string(d.type), (n) => types[n]),
            required: d.$required,
            sensitive: d.sensitive,
          ),
      ];
    }
    return SmsTarget(
      pluginVersion: meta.version,
      messaging: meta.capabilities?.messaging ?? const <String>[],
      params: params,
    );
  }

  FunctionTarget? _resolveFunction(String plugin, String function) {
    final release = active.value;
    if (release == null) return null;
    if (release.functionDisabled(function)) {
      throw LiveControl.disabled(SwitchKind.function, function);
    }
    final grant = (release.meta(plugin).capabilities?.functions ?? const [])
        .where((g) => g.function == function)
        .firstOrNull;
    if (grant == null) return null;
    final module = release.deviceModule(plugin);
    final device = module?.functions
        ?.where((f) => f.name == function)
        .firstOrNull;
    if (module == null || device == null) {
      // FN-006: the server runs only the version this release pins, which
      // the compiler wrote into the plugin's grant.
      return ServerFunctionTarget(
        name: function,
        version: grant.version,
        requiresAttestation: grant.requiresAttestation,
        requiresSca: grant.requiresSca,
      );
    }
    return DeviceFunctionTarget(
      name: function,
      version: device.version,
      moduleHash: hexEncode(module.hash ?? const []),
      module: () => Uint8List.fromList(module.module ?? const []),
      index: device.index,
      timeoutMs: device.timeoutMs,
      memoryBytes: device.memoryBytes,
    );
  }

  /// Checks the device operations of plugin runs against the capabilities
  /// each plugin declares in the active release, and the host's
  /// `allowedCapabilities` (SEC-080).
  late final DeviceGuard _deviceGuard = DeviceGuard(
    capabilities: (plugin) {
      try {
        final caps = active.value?.meta(plugin).capabilities;
        return (
          deviceApis: caps?.deviceApis ?? const <String>[],
          networkDomains: caps?.networkDomains ?? const <String>[],
        );
      } on PluxException {
        return (deviceApis: const <String>[], networkDomains: const <String>[]);
      }
    },
    deepLinks: () => active.value?.meta('').deepLinks,
    report: _report,
    allowed: config.allowedCapabilities,
    limits: () => active.value?.limits ?? const <String, int>{},
  );

  OwnerLifetime? _owners;
  ProviderContainer? _container;

  Future<bool> _ownerErrors(String plugin, ActionError error) =>
      _owners?.current?.errors(plugin, error) ?? Future.value(false);

  /// Runs the app's and the plugins' triggers and error handlers (ACT-002,
  /// ACT-020) with the active release, reaching state through
  /// [container]; `Plux.initialize` connects it.
  void connect(ProviderContainer container) {
    _container = container;
    _owners?.dispose();
    _owners = OwnerLifetime(active, (release) {
      final r = renderer;
      if (r is! PluxRenderer) return null;
      return ReleaseOwners(
        renderer: r,
        release: release,
        container: container,
        environment: () => environment(),
        navigatorKey: () => navigatorKey,
      );
    });
  }

  /// Whether the kill switch of plugin [key] is on (SYN-060). The host's app
  /// stops a mini app with the switch of the mini app's identifier (HST-020).
  bool isPluginOff(String key) =>
      control.value.isOff(SwitchKind.plugin, key, _targetingFacts);

  /// Stops the app's and the plugins' triggers, before the container
  /// they read goes.
  void disconnect() {
    _owners?.dispose();
    _owners = null;
  }

  /// What Plux renders with: locale, theme, consent, the user context and
  /// the auth delegate. `Plux.initialize` connects it to its container.
  PluxEnvironment Function() environment = () => const PluxEnvironment();

  /// Decides each entry of a route (NAV-009, ADR-0040).
  late final RouteGuards guards = RouteGuards(
    release: () => active.value,
    run: (release, page, guard, params) =>
        renderer?.runGuard(
          release,
          page,
          guard,
          params,
          environment(),
          state: _guardState,
          locale: _container?.read(localeControllerProvider).tag,
        ) ??
        Future.value(const GuardFallsBack('no renderer runs guards')),
    convert: (release, page, params) {
      final r = renderer;
      if (r == null) {
        throw const FormatException('no renderer converts parameters');
      }
      return r.textParams(release, page, params);
    },
    report: _report,
    assurance: () => assurance.value,
  );

  /// The app's state and the state of plugin [plugin] ('' for the app), the
  /// roots `app` and `plugin` a guard reads (NAV-009); empty before
  /// [connect] gives the runtime its container.
  Map<String, Object?> _guardState(String plugin) {
    final c = _container;
    if (c == null) return const {};
    return {
      'app': c.read(appStateProvider),
      if (plugin.isNotEmpty) 'plugin': c.read(pluginStateProvider(plugin)),
    };
  }

  /// The active release's native catalogue, or null before one
  /// (ADR-0041).
  NativeDeclarations? natives() {
    final release = active.value;
    final r = renderer;
    if (release == null || r is! PluxRenderer) return null;
    try {
      final app = r.view(release, '');
      return (
        routes: app.nativeRoutes,
        slots: app.nativeSlots,
        actions: app.nativeActions,
        types: r.typesOf(release, ''),
      );
    } on Object catch (e) {
      _report(
        PluxException(PluxErrorCode.bundleMalformed, 'native catalogue: $e'),
      );
      return null;
    }
  }

  /// The root navigator deep links and push payloads open on.
  GlobalKey<NavigatorState>? get navigatorKey =>
      config.navigatorKey ?? config.router?.navigatorKey;

  /// Resolves names and opens routes (ADR-0040).
  late final PluxRouter router = PluxRouter(
    release: () => active.value,
    delegate:
        config.navigationDelegate ??
        config.router?.delegate ??
        const PluxNavigatorDelegate(),
    nativeRoutes: {...?config.router?.routes, ...config.nativeRoutes},
    natives: natives,
    page: (route, params, {required guarded}) =>
        PluxScope(child: routedPluxView(route, params, guarded: guarded)),
    guards: guards,
    fallback: (context, error, plugin) =>
        buildFallback(context, config, error, plugin: plugin),
    types: (release, plugin) {
      final r = renderer;
      return r is PluxRenderer
          ? r.typesOf(release, plugin)
          : const <String, NamedType>{};
    },
    report: _report,
    notFoundBuilder: config.notFoundBuilder,
  );

  /// Opens the route [link] maps to (NAV-008), through its guards, on the
  /// navigator of `PluxConfig.navigatorKey`; false, reported, when no
  /// mapping matches (`PLX-4103`) or there is no navigator (`PLX-4102`).
  Future<bool> handleDeepLink(Uri link) async {
    final r = active.value;
    final target = r == null
        ? null
        : resolveDeepLink(r.meta('').deepLinks, link);
    if (r == null || target == null) {
      // Only the link's scheme, host and path: its query may carry user
      // data (SEC-092).
      final where = '${link.scheme}://${link.host}${link.path}';
      _report(
        PluxException(
          PluxErrorCode.deepLinkUnmapped,
          r == null
              ? 'no release yet to resolve $where'
              : 'no deep link maps $where',
          details: {'link': where},
        ),
      );
      return false;
    }
    return _openTarget(r, target);
  }

  /// Opens [route] with [params] on the host's navigator, through its
  /// guards, for a dev session's open-screen (`DEV-011`); false, reported,
  /// when it cannot be opened. The screen replaces the pages above the
  /// app's entry, so Back returns to the entry and each screen opened
  /// replaces the one before rather than staying alive beneath it (build
  /// log row 431); a route a shell tab starts at opens in that shell, on
  /// that tab, as the shell shows it (build log row 448). Unlike a link's,
  /// the text of a parameter of a composite type (an object, list, map or
  /// money) is JSON, converted strictly by the type (build log row 434).
  Future<bool> openRoute(String route, Map<String, Object?> params) async {
    final r = active.value;
    if (r == null) {
      _report(
        const PluxException(
          PluxErrorCode.navigationRefused,
          'no release yet to open a route of',
        ),
      );
      return false;
    }
    return _openTarget(
      r,
      (route: route, params: params),
      json: true,
      aboveEntry: true,
    );
  }

  /// The keys of the shells on screen, by what shows one of their tabs at
  /// its first page, or answers false when its shell is not on the
  /// current route.
  final Map<bool Function(String tab), String> _shells = {};

  /// Records that the shell [shell] is on screen, showing a tab with
  /// [show], for [openRoute].
  void shellShown(String shell, bool Function(String tab) show) =>
      _shells[show] = shell;

  /// Records that the shell that showed tabs with [show] left.
  void shellGone(bool Function(String tab) show) => _shells.remove(show);

  /// Opens the route a notification's [payload] names under the app's
  /// push payload key (NAV-008), as [handleDeepLink] opens a link.
  Future<bool> handlePushPayload(Map<String, Object?> payload) async {
    if (_approvalPush(payload)) return true;
    final r = active.value;
    final target = r == null
        ? null
        : resolvePushPayload(r.meta('').push, payload);
    if (r == null || target == null) {
      _report(
        const PluxException(
          PluxErrorCode.deepLinkUnmapped,
          'the push payload names no route of this app',
        ),
      );
      return false;
    }
    final opened = await _openTarget(r, target);
    if (opened) triggers.pushOpened();
    return opened;
  }

  /// Opens [target] on the host's navigator: pushed, or with [aboveEntry]
  /// in place of the pages above the app's entry, where a route a shell tab
  /// starts at opens in that shell (build log rows 431 and 448).
  Future<bool> _openTarget(
    ActiveRelease release,
    LinkTarget target, {
    bool json = false,
    bool aboveEntry = false,
  }) async {
    if (navigatorKey?.currentContext == null) {
      _report(
        PluxException(
          PluxErrorCode.navigationRefused,
          'no navigator to open ${target.route} on: set PluxConfig.navigatorKey',
          details: {'route': target.route},
        ),
      );
      return false;
    }
    // A tab's first page is shown in its shell, with no parameters, as the
    // shell shows it, so its switchTab steps have a shell.
    final inShell = aboveEntry ? shellTabOf(target.route) : null;
    final params = inShell == null
        ? await _linkParams(release, target, json: json)
        : const <String, Object?>{};
    final route = inShell == null
        ? await router.resolve(target.route, params)
        : PluxRouteSpec(
            name: target.route,
            builder: (_) => PluxScope(
              child: PluxShell(inShell.shell, initialTab: inShell.tab),
            ),
          );
    final context = navigatorKey?.currentContext;
    if (context == null || !context.mounted) return false;
    if (aboveEntry) {
      final entry = entryRoute.value ?? '';
      router.delegate.popUntil(context, entry);
      // A shell on screen shows the tab itself.
      if (inShell != null &&
          _shells.entries.any(
            (s) => s.value == inShell.shell && s.key(inShell.tab),
          )) {
        return true;
      }
      // The entry itself, pushed above the first route, is replaced.
      if (target.route == entry &&
          (navigatorKey?.currentState?.canPop() ?? false)) {
        unawaited(router.delegate.replace<Object?>(context, route));
        return true;
      }
    }
    unawaited(router.delegate.push<Object?>(context, route));
    return true;
  }

  /// The route a URL names, for router adapters (ADR-0040): [query]'s text
  /// converted by the route's declared types, as a deep link's is, then
  /// resolved through the route's guards.
  Future<PluxRouteSpec> resolveLocation(
    String route,
    Map<String, String> query,
  ) async {
    final r = active.value;
    final params = r == null
        ? query
        : await _linkParams(r, (route: route, params: query));
    return router.resolve(route, params);
  }

  /// A link's parameters in the host's form: text converted by the route's
  /// declared types, and names it does not declare left out, such as a
  /// campaign's query parameters. Text that does not convert stays text,
  /// so entering the page reports it (`PLX-4101`). With [json], text of a
  /// composite type is JSON (`PageRenderer.textParams`).
  Future<Map<String, Object?>> _linkParams(
    ActiveRelease release,
    LinkTarget target, {
    bool json = false,
  }) async {
    final r = renderer;
    final PageRef? page;
    try {
      page = release.page(target.route);
      if (page == null || r == null) return target.params;
      await release.gate.prepare(
        release.bundle(page.plugin).container.sections,
      );
    } on Object {
      return target.params; // the page host reports it
    }
    final declared = r.paramNames(release, page);
    final out = <String, Object?>{};
    for (final MapEntry(:key, :value) in target.params.entries) {
      if (!declared.contains(key)) continue;
      if (value is! String) {
        out[key] = value;
        continue;
      }
      try {
        out.addAll(r.textParams(release, page, {key: value}, json: json));
      } on FormatException {
        out[key] = value;
      }
    }
    return out;
  }

  final StreamController<PluxHostEvent> _hostEvents =
      StreamController.broadcast();

  /// The host events plugins emit (HST-013).
  Stream<PluxHostEvent> get hostEvents => _hostEvents.stream;

  /// Posts a host event; the payload, in PXL form, reaches the host in its
  /// JSON form.
  void emitHostEvent(String name, Map<String, Object?> payload) {
    if (_hostEvents.isClosed) return;
    _hostEvents.add(
      PluxHostEvent(name, {
        for (final e in payload.entries) e.key: toJson(e.value),
      }),
    );
  }

  /// Ticks when a request fails for lack of a connection (USSD-036).
  final ValueNotifier<int> connectionFailures = ValueNotifier(0);

  /// Tells the host what became of an offer to continue over USSD on the
  /// page [route]: never the code or anything of the page's state.
  void ussdOffer(String action, String route) {
    if (_hostEvents.isClosed) return;
    _hostEvents.add(
      PluxHostEvent('pluxUssdOffer', {'action': action, 'route': route}),
    );
  }

  /// Reports a problem to the diagnostics, telemetry and the host.
  void reportProblem(PluxException e) => _report(e);

  /// The messages of the errors from Flutter reported for [_flutterErrorsOf].
  final Set<String> _flutterErrors = {};
  ActiveRelease? _flutterErrorsOf;

  /// Reports [e], an error Flutter gave the host's handler
  /// (`Plux.reportFlutterError`), once per release: Flutter reports a check
  /// that fails on every frame on every frame, and a page that keeps
  /// building one error would flood a dev session's console (build log row
  /// 471). [devOnly] keeps an error that may not be Plux's to the
  /// diagnostics a dev session reads, out of telemetry and the host's
  /// `onError`.
  void reportFlutterProblem(PluxException e, {bool devOnly = false}) {
    final release = active.value;
    if (!identical(release, _flutterErrorsOf)) {
      _flutterErrorsOf = release;
      _flutterErrors.clear();
    }
    if (!_flutterErrors.add(e.message)) return;
    if (!devOnly) return _report(e);
    developer.log(e.toString(), name: 'plux');
    _devBridge?.logger.log(DevLogLevel.error, 'runtime', e.toString());
    diagnostics.record(e);
  }

  /// Loads the app's font assets under the families their files name, so
  /// `fontFamily` tokens and script fallbacks find them (THM-004). A font
  /// that cannot be loaded is reported; text falls back to other families.
  Future<void> _loadFonts(ActiveRelease? release) async {
    if (release == null) return;
    try {
      await loadFonts(
        {
          for (final a in assetsOf(release.bundle('').container))
            if ((a.mediaType == 'font/ttf' || a.mediaType == 'font/otf') &&
                !isIconFontKey(a.key ?? ''))
              hexEncode(a.hash ?? const []): ?release.assetPath(
                hexEncode(a.hash ?? const []),
              ),
        },
        _fonts,
        _verified,
      );
    } on PluxException catch (e) {
      _report(e);
    }
  }

  /// What debugging tools see (`plux_devtools`).
  late final RuntimeDiagnostics diagnostics = RuntimeDiagnostics(
    active,
    lastEvent,
    traces: traces.listenable,
  );

  /// Dispatches app lifecycle, push, host and data-source events to the
  /// triggers that handle them (ACT-002).
  final TriggerHub triggers = TriggerHub();

  /// The latest action run traces (ACT-030).
  final TraceBuffer traces = TraceBuffer(
    capacity: PluxLimit.actionTraceRuns.defaultValue,
  );

  int _mounted = 0;
  bool _pendingActivation = false;
  bool _pendingRevert = false;
  bool _healthyScheduled = false;
  Timer? _healthy;
  bool _disposed = false;
  // Null while nothing ran: a future, even a completed one, delivers its
  // result in a microtask of the zone that created it, so a first future made
  // in a widget test's fake-async zone would stall a later caller's chain.
  Future<void>? _pointerChange;

  /// The typed sync events (SYN-013).
  Stream<SyncEvent> get events => _events.stream;

  /// Plux pages currently mounted.
  int get mountedPages => _mounted;

  Future<PluxStartup> _startup(developer.TimelineTask task) async {
    final reconstruction = config.reconstruction;
    if (reconstruction != null) return _startReconstruction(reconstruction);
    // The sync isolate began the launch as it started.
    final WorkerLaunch(:before, :pointer, :baselineError) = _worker.launched!;
    if (baselineError != null) _report(baselineError);
    try {
      settings.value = _worker.startSettings ?? settings.value;
    } on StateError catch (e) {
      _report(
        PluxException(PluxErrorCode.syncFailed, 'settings: ${e.message}'),
      );
    }
    if (before != null && pointer.active != before) {
      _emit(SyncRolledBack(before, pointer.active!));
      _report(
        PluxException(
          PluxErrorCode.revertedToLastKnownGood,
          'release $before failed its trial; back to ${pointer.active}',
        ),
      );
    }
    // The switches and the pending update of the last document, before any
    // page shows; the check for a newer one follows below.
    _applyStoredControl();
    await _timed(task, 'load', _load);
    // Before the first sync, so the flush after it carries the session's
    // start with the release the device runs.
    _startSession();
    _controlPoller.resume();
    // The app is in the foreground now; the sheet needs a screen first.
    WidgetsBinding.instance.addPostFrameCallback((_) => _checkApprovals());
    final timeout = config.startup.timeout;
    if (active.value == null) {
      final r = await sync();
      if (r.outcome == SyncOutcome.staged) await _activateNow();
      final ready = active.value?.sequence;
      return PluxStartup._(
        ready,
        ready == null
            ? r.error ??
                  const PluxException(PluxErrorCode.syncFailed, 'no release')
            : null,
      );
    }
    if (timeout != null) {
      try {
        final r = await sync().timeout(timeout);
        if (r.outcome == SyncOutcome.staged) await _activateNow();
      } on TimeoutException {
        // Continue with what is on disk; the sync goes on in the background.
      }
    } else {
      unawaited(sync());
    }
    return PluxStartup._(active.value?.sequence, null);
  }

  /// Starts in reconstruction mode (SEC-142): the sync isolate verifies the
  /// release against the embedded keys and installs it (SEC-052), and it is
  /// mapped like any active release. Nothing is synced, and no control
  /// document is fetched. A release that fails verification leaves no
  /// active release, and the error is the startup's.
  Future<PluxStartup> _startReconstruction(PluxReconstruction release) async {
    try {
      reconstructionMoment = await _worker.importReconstruction(release);
    } on PluxException catch (e) {
      _report(e);
      return PluxStartup._(null, e);
    }
    await _load();
    final sequence = active.value?.sequence;
    return PluxStartup._(
      sequence,
      sequence == null
          ? const PluxException(
              PluxErrorCode.bundleMalformed,
              'the reconstruction release could not be opened',
            )
          : null,
    );
  }

  /// Checks the signed control document now (SYN-060) and applies it:
  /// kill switches take effect at once, a forced rollback activates the
  /// retained release, and a mandatory update is fetched and activated
  /// before any page shows again. Never throws.
  Future<void> checkControl() async {
    if (_disposed || reconstructing) return;
    final ControlOutcome outcome;
    try {
      outcome = await _worker.control();
    } on Object catch (e) {
      developer.log('control check failed: ${e.runtimeType}', name: 'plux');
      return;
    }
    if (_disposed) return;
    await _applyControl(outcome);
  }

  /// Has the server hold [token] for the silent push (SYN-060), or none.
  /// Never throws.
  Future<void> setPushToken(PluxPushToken? token) async {
    if (_disposed || reconstructing) return;
    try {
      await _worker.setPushToken(token);
    } on Object catch (e) {
      developer.log('push token not noted: ${e.runtimeType}', name: 'plux');
    }
  }

  /// Handles the data message of a silent push (SYN-060, Q22): one that
  /// carries the Plux marker asks for an immediate control check, anything
  /// else is ignored. Completes with whether a check ran.
  Future<bool> handleSilentPush(Map<String, Object?> payload) async {
    if (_approvalPush(payload)) return true;
    if (_disposed || reconstructing || !isControlPush(payload, config.appId)) {
      return false;
    }
    await _controlPoller.checkNow();
    return true;
  }

  /// Puts the document kept from the last launch in force (SYN-060): its
  /// switches hold, and so does its mandatory update while it is fresh.
  void _applyStoredControl() {
    final stored = ControlDocumentStore(_root).read();
    if (stored != null) _refreshControl(stored.snapshot);
  }

  Future<void> _applyControl(ControlOutcome outcome) async {
    final snapshot = outcome.snapshot;
    if (outcome.fresh) _reportedControl.clear();
    if (outcome.error case final PluxException error) _reportControl(error);
    if (outcome.expired && snapshot != null) {
      _reportControl(
        PluxException(
          PluxErrorCode.controlDocumentExpired,
          'control document ${snapshot.version} has expired; its kill '
          'switches stay in force',
        ),
      );
    }
    if (snapshot == null) return;
    final before = control.value.snapshot;
    _refreshControl(snapshot);
    final rolledBack = outcome.rolledBackTo;
    if (rolledBack != null) {
      await _serially(_load);
      _report(
        PluxException(
          PluxErrorCode.forcedRollbackApplied,
          'release $rolledBack is active again by order of control '
          'document ${snapshot.version}',
          details: {'sequence': '$rolledBack'},
        ),
      );
    }
    if (outcome.fresh || rolledBack != null) {
      _recordApplied(snapshot, before, rolledBack);
    }
  }

  /// Reports a control problem once until a fresh document arrives, so a
  /// server that keeps answering the same wrong thing is not a stream of
  /// reports every five minutes.
  void _reportControl(PluxException error) {
    if (_reportedControl.add(error.code)) _report(error);
  }

  void _recordApplied(
    ControlSnapshot snapshot,
    ControlSnapshot? before,
    int? rolledBack,
  ) {
    final pending = control.value.pendingUpdate;
    telemetry.record(
      'control_applied',
      fields: {
        'version': snapshot.version,
        'switches': snapshot.switches.length,
        'switches_changed': snapshot.switchesChangedFrom(before),
        'outcome': rolledBack != null
            ? 'rolled_back'
            : pending != null
            ? 'update_pending'
            : 'applied',
        'rolled_back_to': ?rolledBack,
      },
    );
  }

  /// Makes [next], or the document in force, current: recomputes whether a
  /// mandatory update is pending and asks the pages to rebuild when
  /// something they depend on changed.
  void _refreshControl([ControlSnapshot? next]) {
    final snapshot = next ?? control.value.snapshot;
    if (snapshot == null) return;
    final pending = _pendingUpdate(snapshot);
    final now = control.value;
    final unchanged =
        now.snapshot?.version == snapshot.version &&
        now.pendingUpdate?.releaseSequence == pending?.releaseSequence;
    if (!unchanged) {
      control.value = LiveControl(snapshot: snapshot, pendingUpdate: pending);
    }
    if (pending != null) _awaitUpdate(snapshot.version, pending);
  }

  /// The mandatory update of [snapshot] still to be activated, or null.
  /// An expired document no longer holds the app back: only its switches
  /// are kept in force.
  MandatoryUpdate? _pendingUpdate(ControlSnapshot snapshot) {
    final update = snapshot.mandatory;
    if (update == null || !_clock().isBefore(snapshot.expiresAt)) return null;
    // While a rollback stands, the channel need not offer any release up to
    // the last one it withdraws, so waiting for one of those could keep the
    // pages off the screen until the order is withdrawn.
    final rollback = snapshot.rollback;
    if (rollback != null &&
        (rollback.withdraws(update.releaseSequence) ||
            update.releaseSequence <= rollback.releaseSequence)) {
      return null;
    }
    final have = active.value?.sequence;
    return have != null && have >= update.releaseSequence ? null : update;
  }

  void _awaitUpdate(int version, MandatoryUpdate update) {
    if (_updateReportedVersion != version) {
      _updateReportedVersion = version;
      _report(
        PluxException(
          PluxErrorCode.mandatoryUpdatePending,
          'release ${update.releaseId} must be active before a page shows',
          details: {'sequence': '${update.releaseSequence}'},
        ),
      );
    }
    unawaited(_fulfilUpdate());
  }

  /// Fetches the release a mandatory update names and activates it, now:
  /// the update screen has replaced the pages, so nothing holds the old
  /// release (REL-070). A sync that cannot reach the server leaves the
  /// update pending; the next check tries again.
  Future<void> _fulfilUpdate() async {
    if (_fulfilling || _disposed) return;
    _fulfilling = true;
    final before = active.value?.sequence;
    try {
      final r = await sync();
      if (r.outcome == SyncOutcome.staged || _reopen().staged != null) {
        await _activateNow();
      }
    } finally {
      _fulfilling = false;
    }
    // Only a release that arrived is a reason to look for the next one now;
    // otherwise this would ask the server again and again without a pause.
    if (active.value?.sequence != before) _refreshControl();
  }

  /// Syncs now (SYN-002); a running sync is joined, and [SyncRun.progress]
  /// carries its events from now on.
  SyncRun sync() {
    if (reconstructing) {
      // The reconstruction is a fixed, read-only release (SEC-142).
      return SyncRun(
        Future.value(
          SyncResult(
            outcome: SyncOutcome.upToDate,
            duration: Duration.zero,
            sequence: active.value?.sequence,
          ),
        ),
        const Stream<SyncEvent>.empty(),
      );
    }
    final progress = StreamController<SyncEvent>();
    final forward = _events.stream.listen(progress.add);
    Future<SyncResult> run() async {
      try {
        // The context is read when the sync is asked for, not after the
        // lock is held: by then the host may have moved on.
        final context = _syncContext();
        final r = await _syncLock.guard(
          () => _worker.sync(_emit, context: context),
        );
        if (r.settings != null) settings.value = r.settings!;
        if (r.assurance != null) {
          assurance.value = math.min(r.assurance!, _assuranceCeiling);
        }
        if (r.configError != null) _report(r.configError!);
        _refreshSwitches();
        final activation = r.outcome == SyncOutcome.staged ? _onStaged() : null;
        // The radio is awake: record the result and send what is buffered
        // (SYN-015, ADR-0034), after an immediate activation, so the
        // upload carries its installed report (SEC-142, QA-007).
        telemetry.record('sync_result', fields: r.toTelemetry());
        unawaited(_flushAfter(activation));
        return r;
      } finally {
        await forward.cancel();
        // Not awaited: it completes only once someone reads the stream.
        unawaited(progress.close());
      }
    }

    return SyncRun(run(), progress.stream);
  }

  /// Applies the switches a manifest check brought to the active release
  /// (RT-022, REL-030). The control state is set anew so that the views on
  /// screen ask again.
  void _refreshSwitches() {
    if (_disposed || !(active.value?.refreshControl() ?? false)) return;
    final now = control.value;
    control.value = LiveControl(
      snapshot: now.snapshot,
      pendingUpdate: now.pendingUpdate,
    );
  }

  late final ForegroundSyncLock _syncLock = ForegroundSyncLock(
    overrides.syncLock ?? const ChannelSyncLock(),
    onWarning: (m) => developer.log(m, name: 'plux', level: 900),
  );

  void _emit(SyncEvent e) {
    lastEvent.value = e;
    if (e is SyncFailed) _report(e.error);
    if (!_events.isClosed) _events.add(e);
  }

  Future<void> _onStaged() async {
    if (config.activation == ActivationPolicy.nextLaunch) return;
    _pendingActivation = true;
    await _atSafePoint();
  }

  /// Flushes the telemetry once [activation], if any, has ended; a failed
  /// activation is logged and still flushes.
  Future<void> _flushAfter(Future<void>? activation) async {
    try {
      await activation;
    } on Object catch (e) {
      developer.log('activation: $e', name: 'plux');
    }
    await flushTelemetry();
  }

  /// Activates or reverts when no Plux page is mounted (SYN-004, SYN-006).
  Future<void> _atSafePoint() => _serially(() async {
    if (_mounted > 0 || _disposed) return;
    if (_pendingRevert) {
      _pendingRevert = false;
      final from = active.value?.sequence;
      final p = await _worker.revert();
      if (from != null && p.active != from) {
        await _load();
        _emit(SyncRolledBack(from, p.active!));
        _report(
          PluxException(
            PluxErrorCode.revertedToLastKnownGood,
            'release $from failed its trial; back to ${p.active}',
          ),
        );
      }
    }
    if (_pendingActivation) {
      _pendingActivation = false;
      await _activate();
    }
  });

  Future<void> _activateNow() => _serially(_activate);

  /// Runs pointer changes one at a time: a sync that stages during startup
  /// schedules a safe point while startup activates the same release.
  Future<void> _serially(Future<void> Function() step) {
    final next = (_pointerChange ?? Future<void>.value()).then((_) => step());
    _pointerChange = next.catchError((Object _) {});
    return next;
  }

  Future<void> _activate() async {
    if (_reopen().staged == null) return;
    final before = active.value?.sequence;
    await _worker.activate();
    await _load();
    final seq = active.value?.sequence;
    if (seq != null && seq != before) _emit(SyncActivated(seq));
  }

  /// Pairs this app with the dev session of [pairing], a scanned link or a
  /// typed code (`DEV-040`, `DEV-002`).
  ///
  /// Builds the overlay applier over this runtime's store and active
  /// release, verified against [devRootKeys] (the development keys the host
  /// pinned, never the production ones), the command handler over this
  /// runtime, and a device token of its own on the UI isolate, then pairs.
  /// [extensions] carry out the commands of later slices. With [keepAs],
  /// the app's name, the last dev bundle set applied is kept after the
  /// session, sealed, and opens again with [openKeptDevApp] (`DEV-004`,
  /// ADR-0118); without it the overlay is discarded when the session ends.
  /// Throws a [StateError] in a build without devtools (`DEV-050`) or
  /// before the runtime is connected to its container.
  Future<PluxDevPairing> pairDevSession(
    DevPairingCredential pairing, {
    required List<PluxPublicKey> devRootKeys,
    Map<String, DevCommandHandler> extensions = const {},
    String deviceName = '',
    String? keepAs,
  }) async {
    if (!kPluxDevtools) {
      throw StateError('the dev channel is not part of this build');
    }
    final container = _container;
    if (container == null) {
      throw StateError('the runtime is not connected to its container');
    }
    final commands = RuntimeDevCommands(
      runtime: this,
      container: container,
      extensions: extensions,
    );
    final api = PluxApiClient(_httpClient(), config.endpoint);
    final auth = DeviceAuth(
      api: api,
      keys: (overrides.deviceKeys ?? PlatformDeviceKeys.new)(),
      attestation: (overrides.attestation ?? _platformAttestation(config))(),
      credentials: (overrides.credentials ?? _platformCredentials(config))(),
      appId: config.appId,
      environment: config.environment,
      device: DeviceInfo(
        platform: Platform.operatingSystem,
        osVersion: deviceOsVersion(Platform.operatingSystemVersion),
        runtimeVersion: PluxRuntimeInfo.version,
        hostBuild: config.hostBuild,
      ),
    );
    final applier = _devApplier(
      container,
      devRootKeys,
      keepAs == null ? null : _devKeep(keepAs),
      DeviceObjectAccess(api: api, auth: auth),
    );
    try {
      final channel = await DevChannel.pair(
        pairing,
        api: api,
        token: await auth.token(),
        applier: applier,
        commands: commands,
        deviceName: deviceName,
        platform: Platform.operatingSystem,
        webSocketClient: config.webSocketClient,
      );
      streamDevEvents(channel);
      return PluxDevPairing(
        channel: channel,
        applier: applier,
        onClose: stopDevEvents,
      );
    } on Object {
      await applier.discard();
      rethrow;
    }
  }

  /// The overlay applier of a dev session or a kept app over this
  /// runtime's store and active release, verified against [devRootKeys]
  /// (development keys the host pinned, never the production ones). It
  /// downloads the session's files with the credentials of [objects].
  DevOverlayApplier _devApplier(
    ProviderContainer container,
    List<PluxPublicKey> devRootKeys,
    DevKeep? keep,
    ObjectAccess objects,
  ) => DevOverlayApplier(
    storeRoot: _root,
    active: active,
    app: config.appId,
    environment: config.environment,
    channel: config.channel,
    devRootKeys: [for (final k in devRootKeys) k.toTrustedKey()],
    limits: _limits,
    httpClient: _httpClient,
    objects: objects,
    assets: assets,
    downloadParallelism: config.downloadParallelism,
    diskQuota: config.diskQuota,
    rootIsolateToken: RootIsolateToken.instance,
    supportsFeature: features.supports,
    runtimeVersion: PluxRuntimeInfo.version,
    reloadProduction: _load,
    // The compiler names scopes of pages only. The app's and a plugin's
    // entries keep their values by name and type in every new release.
    hotApplied: _devPages?.applied,
    resetScopes: (page, scopes) => _devPages?.reset(page, scopes),
    report: _report,
    live: () => control.value,
    facts: _targetingFacts,
    keep: keep,
  );

  /// How this app's dev bundles are kept (ADR-0118): sealed under a data key
  /// of this app and environment, held like the stores' keys (SEC-073).
  DevKeep _devKeep(String name) => DevKeep(
    name: name,
    secrets: _keySecrets,
    keyName: devKeptKeyName(config.appId, config.environment),
  );

  /// Opens the dev bundles kept for this app (`DEV-004`, ADR-0118): the
  /// last set a dev session applied, verified again under [devRootKeys]
  /// before anything is parsed (`SEC-052`), becomes the release pages render
  /// from, without a session. Returns what was opened, or null when nothing
  /// is kept. Throws a [PluxException] when the kept set does not verify
  /// (`PLX-9230`; it is deleted) or needs what this runtime lacks, and a
  /// [StateError] in a build without devtools or before the runtime is
  /// connected to its container.
  Future<PluxKeptDevApp?> openKeptDevApp({
    required List<PluxPublicKey> devRootKeys,
  }) async {
    if (!kPluxDevtools) {
      throw StateError('the dev channel is not part of this build');
    }
    final container = _container;
    if (container == null) {
      throw StateError('the runtime is not connected to its container');
    }
    final about = readDevKeptAbout('$_root/$devOverlayDirectory');
    return _devApplier(
      container,
      devRootKeys,
      _devKeep(about?.name ?? config.appId),
      _worker,
    ).openKept();
  }

  /// What the pages on screen keep when a dev bundle is hot-applied
  /// (`DEV-010`); null in a build without devtools.
  final DevPageState? _devPages = kPluxDevtools ? DevPageState() : null;

  DevEventBridge? _devBridge;

  /// The bridge that streams this runtime's events to a dev session, or null
  /// while none is paired (DEV-020).
  DevEventBridge? get devBridge => _devBridge;

  void _devState(
    ScopeModel model,
    Map<String, Object?> previous,
    Map<String, Object?> next,
  ) => _devBridge?.stateTap(model, previous, next);

  /// Streams every runtime event source to [sink] until [stopDevEvents]
  /// (DEV-020, ACT-030, FN-036): network calls, function calls, state
  /// changes, action traces, problems, log lines, sync stages and frame
  /// timings. Replaces an earlier sink. Does nothing without
  /// [kPluxDevtools].
  void streamDevEvents(DevEventSink sink) {
    if (!kPluxDevtools) return;
    stopDevEvents();
    final bridge = DevEventBridge(
      diagnostics: diagnostics,
      stateDiffBytes: limit(PluxLimit.devtoolsStateDiffBytes),
    );
    _devBridge = bridge;
    if (!reconstructing) _dataServices.client.devTap = bridge.networkTap;
    _functions.devTap = bridge.functionTap;
    bridge.attach(sink);
  }

  /// Stops streaming and clears every tap.
  void stopDevEvents() {
    final bridge = _devBridge;
    if (bridge == null) return;
    _devBridge = null;
    if (!reconstructing) _dataServices.client.devTap = null;
    _functions.devTap = null;
    bridge.detach();
  }

  StorePointer _reopen() => ReleaseStore.open(_store.root).pointer;

  /// Maps the active release from the store's current pointer. The
  /// confidential bundles of the release are decrypted into memory first,
  /// off the UI isolate, once per launch (SEC-053); a release whose key or
  /// bundle does not open is reported and leaves no active release.
  Future<void> _load() async {
    final store = ReleaseStore.open(_store.root);
    final seq = store.pointer.active;
    final record = seq == null ? null : store.record(seq);
    final previous = active.value;
    if (record == null) {
      active.value = null;
    } else {
      try {
        final decrypted = await _confidential.open(record, store);
        _confidential.retain({
          for (final b in record.bundles)
            if (b.confidential) b.hash,
        });
        active.value = ActiveRelease.open(
          store,
          record,
          _limits,
          report: _report,
          decrypted: decrypted,
          live: () => control.value,
          facts: _targetingFacts,
        );
      } on PluxException catch (e) {
        _report(e);
        active.value = null;
      }
    }
    previous?.retire();
    _refreshControl();
    final now = active.value?.sequence;
    if (now != null && now != previous?.sequence) {
      unawaited(_reportInstalled(now));
    }
  }

  /// Tells the server which release this device runs and what the user saw
  /// it in (SEC-142). A report that cannot be sent is lost.
  Future<void> _reportInstalled(int sequence) async {
    if (_disposed) return;
    try {
      await _worker.reportInstalled(sequence, _installedContext());
    } on Object catch (_) {
      // Not reported; nothing depends on it.
    }
  }

  /// The theme in use, the text scale and the host's pseudonymous user
  /// identifier, read now: the inputs of a reconstruction (SEC-142). The
  /// user reference is the identifier `setUserContext` gave, never another
  /// personal value.
  InstalledContext _installedContext() {
    final dispatcher = WidgetsBinding.instance.platformDispatcher;
    final env = environment();
    final dark = switch (env.themeMode) {
      ThemeMode.dark => true,
      ThemeMode.light => false,
      ThemeMode.system => dispatcher.platformBrightness == ui.Brightness.dark,
    };
    return InstalledContext(
      theme: dark ? 'dark' : 'light',
      textScalePercent: (dispatcher.textScaleFactor * 100).round(),
      userRef: env.user?.id ?? '',
    );
  }

  /// A page mounted: it holds the active release until [unmount].
  ActiveRelease? mount() {
    final r = active.value;
    if (r == null) return null;
    r.acquire();
    _mounted++;
    return r;
  }

  /// A page unmounted; at zero mounted pages a pending activation runs.
  void unmount(ActiveRelease release) {
    release.releaseLease();
    if (_mounted > 0) _mounted--;
    if (_mounted == 0) unawaited(_atSafePoint());
  }

  /// A Plux page rendered its first frame; after the healthy period the
  /// launch counts as healthy (SYN-006).
  void firstFrame() {
    if (_healthyScheduled) return;
    _healthyScheduled = true;
    // A runtime timer, not a widget's: it lives in the root zone.
    _healthy = Zone.root.createTimer(
      overrides.healthyAfter,
      () => unawaited(_worker.markHealthy()),
    );
  }

  /// A failure attributed to Plux (a page's root boundary fell back, or an
  /// uncaught runtime error): counts against the trial (SYN-006).
  Future<void> failure(PluxException error) async {
    _report(error);
    final p = await _worker.recordFailure();
    final t = p.trial;
    if (t != null && t.failures >= 3 && p.active == t.sequence) {
      _pendingRevert = true;
      await _atSafePoint();
    }
  }

  @override
  void didHaveMemoryPressure() {
    final r = renderer;
    if (r is PluxRenderer) r.memoryPressure();
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (state == AppLifecycleState.paused) triggers.appPaused();
    if (state == AppLifecycleState.resumed) {
      triggers.appResumed();
      _retryImages();
      if (!reconstructing) {
        _dataServices.appResumed();
        _controlPoller.resume();
        _checkApprovals();
      }
    }
    if (state == AppLifecycleState.paused) {
      _controlPoller.pause();
      // Reaching the background normally ends the launch healthily.
      if (_healthyScheduled) unawaited(_worker.markHealthy());
      if (_inForeground) {
        _endStretch();
        _backgroundSince = _clock();
        unawaited(flushTelemetry());
      }
      unawaited(statePersistence.flush());
    } else if (state == AppLifecycleState.resumed && !_inForeground) {
      final away = _clock().difference(_backgroundSince!);
      if (away >= sessionTimeout) {
        _startSession();
      } else {
        _foregroundSince = _clock();
        _backgroundSince = null;
      }
    }
  }

  /// Schedules or cancels the background sync task as the configuration
  /// says (SYN-014). A refusal is reported and never fails the start.
  Future<void> _applyBackgroundSync(
    BackgroundSyncDescriptor Function() descriptor,
  ) async {
    final sync = config.backgroundSync;
    try {
      if (sync.enabled && config.httpClient != null) {
        throw const PluxException(
          PluxErrorCode.backgroundSyncFailed,
          'background sync uses the platform HTTP client and cannot run '
          'with PluxConfig.httpClient',
        );
      }
      await BackgroundSyncScheduler(
        platform:
            overrides.backgroundSync ?? const ChannelBackgroundSyncPlatform(),
        storeRoot: _root,
      ).apply(
        sync,
        descriptor: descriptor,
        callbackHandle: () {
          final handle = ui.PluginUtilities.getCallbackHandle(
            pluxBackgroundSyncMain,
          );
          if (handle == null) {
            throw const PluxException(
              PluxErrorCode.backgroundSyncFailed,
              'the background entry point has no callback handle',
            );
          }
          return handle.toRawHandle();
        },
      );
    } on PluxException catch (e) {
      _report(e);
    } on Object catch (e) {
      _report(
        PluxException(
          PluxErrorCode.backgroundSyncFailed,
          'background sync cannot be scheduled: ${e.runtimeType}',
        ),
      );
    }
  }

  void _report(PluxException e) {
    developer.log(e.toString(), name: 'plux');
    _devBridge?.logger.log(DevLogLevel.error, 'runtime', e.toString());
    diagnostics.record(e);
    telemetry.error(e);
    // A pin mismatch is a security event of its own (SEC-041): the host
    // and the time, never the certificate.
    if (e.code == PluxErrorCode.certificatePinMismatch) {
      telemetry.record('pin_failure', fields: {'host': e.details['host']});
    }
    config.onError?.call(e, null);
    if (e.code == PluxErrorCode.dataNetworkFailed) connectionFailures.value++;
  }

  /// Stops the sync isolate and releases every mapping.
  Future<void> dispose() async {
    stopDevEvents();
    detachSecurity();
    disconnect();
    secureUi.dispose();
    WidgetsBinding.instance.removeObserver(this);
    _flushEvery?.cancel();
    _controlPoller.close();
    if (_inForeground) _endStretch();
    // The sync isolate handles messages in order: once this answers, every
    // event recorded before it is in the buffer, for the next launch. A
    // sync in progress would hold the answer, so the wait is bounded.
    await _worker.settle().timeout(
      const Duration(seconds: 1),
      onTimeout: () {},
    );
    await statePersistence.flush();
    // Open streams and the outbox's replay timer stop with the runtime.
    if (!reconstructing) await _dataServices.close();
    // A host's adapter is the host's to close.
    if (config.databaseAdapter == null) await _dbAdapter.close();
    _disposed = true;
    _healthy?.cancel();
    diagnostics.dispose();
    await _worker.close();
    await _events.close();
    await _hostEvents.close();
    active.value?.retire();
    active.value = null;
    // A reconstruction may hold data its subject never consented to keep:
    // its store does not outlive the runtime (SEC-142).
    if (reconstructing) _deleteRoot(_root);
  }

  /// The store of reconstruction [id] under [base]. The ID comes from the
  /// server, so it is reduced to safe characters and prefixed, which keeps
  /// it a single path segment whatever it holds.
  static String _reconstructionRoot(String base, String id) =>
      '$base/reconstruction/r-${_safe(id)}';

  static void _deleteRoot(String root) {
    try {
      final dir = Directory(root);
      if (dir.existsSync()) dir.deleteSync(recursive: true);
    } on FileSystemException catch (e) {
      developer.log('reconstruction store not removed: $e', name: 'plux');
    }
  }

  static String _safe(String s) => s.replaceAll(RegExp('[^A-Za-z0-9._-]'), '_');

  static Future<List<PluxPublicKey>> _bundledKeys(String? baseline) async {
    if (baseline == null) return const [];
    try {
      return PluxPublicKey.parseKeysJson(
        await rootBundle.loadString('$baseline/keys.json', cache: false),
      );
    } on FlutterError {
      return const [];
    }
  }

  /// The file [name] that `plux pull` writes beside `keys.json`, or null when
  /// the app has none: `root.json`, the anchor of the update metadata
  /// (SEC-051), and `baseline.json`, the release's index (SYN-007).
  static Future<Uint8List?> _bundled(String? baseline, String name) async {
    if (baseline == null) return null;
    try {
      final data = await rootBundle.load('$baseline/$name');
      return data.buffer.asUint8List(data.offsetInBytes, data.lengthInBytes);
    } on FlutterError {
      return null;
    }
  }

  /// Where the session with the application is kept: the platform's secret
  /// store, each value wrapped by a key in secure hardware (SEC-111).
  static SecretStore Function() _sessionSecrets(RuntimeOverrides o) {
    final inner = o.configSecrets ?? PlatformSecretStore.new;
    final wrapper = o.keyWrapper;
    return () => HardwareWrappedSecretStore(
      inner(),
      wrapper?.call() ?? const PlatformKeyWrapper(),
    );
  }

  /// The platform's attestation, created on the sync isolate. This is the
  /// one place `PlatformAttestation` is constructed, from the app, the
  /// environment, `playIntegrityCloudProjectNumber` and `hostBuild`.
  static Attestation Function() _platformAttestation(PluxConfig c) {
    // Copied out of the config: the closure runs on the sync isolate and
    // must not capture PluxConfig, which is not sendable.
    final appId = c.appId;
    final environment = c.environment;
    final cloudProjectNumber = c.playIntegrityCloudProjectNumber;
    final buildId = c.hostBuild;
    return () => PlatformAttestation(
      appId: appId,
      environment: environment,
      cloudProjectNumber: cloudProjectNumber,
      buildId: buildId,
    );
  }

  static CredentialStore Function() _platformCredentials(PluxConfig c) {
    final name = 'device.${_safe(c.appId)}.${_safe(c.environment)}'
        .toLowerCase();
    return () => PlatformCredentialStore(name);
  }
}

/// The entry route of the release a notifier holds, as it changes.
final class _EntryRoute extends ChangeNotifier
    implements ValueListenable<String?> {
  _EntryRoute(this._active) {
    _value = _read();
    _active.addListener(_changed);
  }

  final ValueListenable<ActiveRelease?> _active;
  String? _value;

  @override
  String? get value => _value;

  String? _read() {
    try {
      final route = _active.value?.entryRoute;
      return route == null || route.isEmpty ? null : route;
    } on Object {
      // A release without an app bundle names no entry route.
      return null;
    }
  }

  void _changed() {
    final next = _read();
    if (next == _value) return;
    _value = next;
    notifyListeners();
  }
}
