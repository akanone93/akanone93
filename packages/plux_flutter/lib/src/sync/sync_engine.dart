// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// One sync of every plugin of the app (SYN-001, ADR-0021): credential,
/// manifest, verification, plan, downloads, delta application and
/// verification with one full-bundle retry (SYN-011), and staging. It runs
/// on the sync isolate (L-6); activation is the runtime's decision
/// (SYN-004).
library;

import 'dart:developer' as developer;
import 'dart:io';
import 'dart:math' as math;
import 'dart:typed_data';

import 'package:crypto/crypto.dart';
import 'package:flutter/foundation.dart' show kReleaseMode;
import 'package:plux_flutter/src/assets/assets.dart';
import 'package:plux_flutter/src/bundle/container.dart';
import 'package:plux_flutter/src/bundle/fbs/bundle_fbs_generated.dart' as fbs;
import 'package:plux_flutter/src/delta/delta.dart';
import 'package:plux_flutter/src/errors/plux_exception.dart';
import 'package:plux_flutter/src/mmap/mapped_file.dart';
import 'package:plux_flutter/src/schema/limits.g.dart';
import 'package:plux_flutter/src/sealed/application_calls.dart';
import 'package:plux_flutter/src/sealed/application_security.dart';
import 'package:plux_flutter/src/security/aead.dart';
import 'package:plux_flutter/src/security/attestation.dart';
import 'package:plux_flutter/src/security/confidential.dart';
import 'package:plux_flutter/src/security/content_key.dart';
import 'package:plux_flutter/src/security/device_keys.dart';
import 'package:plux_flutter/src/security/pins.dart';
import 'package:plux_flutter/src/security/security_config.dart';
import 'package:plux_flutter/src/store/control_store.dart';
import 'package:plux_flutter/src/store/kv_store.dart' show SecretStore;
import 'package:plux_flutter/src/store/metadata_state.dart';
import 'package:plux_flutter/src/store/release_record.dart';
import 'package:plux_flutter/src/store/release_store.dart';
import 'package:plux_flutter/src/sync/api_client.dart';
import 'package:plux_flutter/src/sync/control_sync.dart';
import 'package:plux_flutter/src/sync/device_auth.dart';
import 'package:plux_flutter/src/sync/device_targeting.dart';
import 'package:plux_flutter/src/sync/downloader.dart';
import 'package:plux_flutter/src/sync/gateway_agent.dart';
import 'package:plux_flutter/src/sync/metadata_sync.dart';
import 'package:plux_flutter/src/sync/object_access.dart';
import 'package:plux_flutter/src/sync/push_token.dart';
import 'package:plux_flutter/src/sync/sync_event.dart';
import 'package:plux_flutter/src/verify/bundle_verifier.dart';
import 'package:plux_flutter/src/verify/manifest.dart';

/// Keeps the device credential; the platform implementation encrypts it
/// under a platform-held key (ADR-0029).
abstract interface class CredentialStore {
  /// The stored credential, or null.
  Future<DeviceCredential?> read();

  /// Stores [credential].
  Future<void> write(DeviceCredential credential);

  /// Forgets the credential.
  Future<void> clear();
}

/// A credential store in memory, for tests and development.
final class MemoryCredentialStore implements CredentialStore {
  DeviceCredential? _value;

  @override
  Future<DeviceCredential?> read() async => _value;

  @override
  Future<void> write(DeviceCredential credential) async => _value = credential;

  @override
  Future<void> clear() async => _value = null;
}

/// A secret store in memory, for tests and development; the platform's
/// keeps secrets encrypted under a key it holds (ADR-0029).
final class MemorySecretStore implements SecretStore {
  /// The secrets, by name.
  final Map<String, String> values = {};

  @override
  Future<String?> read(String name) async => values[name];

  @override
  Future<void> write(String name, String value) async => values[name] = value;

  @override
  Future<void> delete(String name) async => values.remove(name);
}

/// What a sync needs to know about the app and this runtime.
final class SyncConfig {
  /// Creates the configuration.
  const SyncConfig({
    required this.appId,
    required this.environment,
    required this.channel,
    required this.keys,
    required this.device,
    required this.supportsFeature,
    required this.verifierLimits,
    this.diskQuota = 200 * 1024 * 1024,
    this.maxBundleSize = 20 * 1024 * 1024,
    this.assets = AssetDevice.plain,
    this.locale = '',
    this.production = kReleaseMode,
    this.rootDocument,
    this.pins,
    this.enrolSca = false,
    this.application,
  });

  /// The app.
  final String appId;

  /// The environment key.
  final String environment;

  /// The channel key.
  final String channel;

  /// The embedded keys (SEC-051).
  final List<TrustedKey> keys;

  /// This device and runtime.
  final DeviceInfo device;

  /// Whether this runtime supports a required feature (BND-008).
  final bool Function(String feature) supportsFeature;

  /// The FlatBuffers verifier's limits.
  final VerifierLimits verifierLimits;

  /// The most bytes the store may use whatever the app allows: the host's
  /// `PluxConfig.diskQuota`. The quota in effect is the `device.diskQuota`
  /// of the release's signed app bundle within this cap (SYN-012,
  /// LIM-004).
  final int diskQuota;

  /// The largest bundle accepted (`bundle.pluginSize`).
  final int maxBundleSize;

  /// What decides which file of each asset this device downloads.
  final AssetDevice assets;

  /// The BCP 47 tag of the locale the device shows, or empty: the files an
  /// asset has for it are fetched before those for the other locales
  /// (I18N-012).
  final String locale;

  /// Whether this is a production runtime, which refuses update metadata
  /// and keys of the `development` environment type (SEC-056). A release
  /// build by default.
  final bool production;

  /// The root file the app embeds (`root.json` beside `keys.json`), the
  /// trust anchor of the update metadata in preference to the root made
  /// from [keys] (SEC-051).
  final Uint8List? rootDocument;

  /// The pins of the Plux server the HTTP client enforces; the pins of a
  /// verified root replace them (SEC-041). It must be the very object the
  /// client was made with.
  final PinSet? pins;

  /// Whether registration creates the SCA key and registers it with the
  /// server (SEC-027): `PluxConfig.strongCustomerAuthentication`.
  final bool enrolSca;

  /// The application behind the gateway (SEC-033): `PluxConfig.application`.
  final PluxApplicationSecurity? application;
}

/// Runs syncs against one store.
final class SyncEngine {
  /// Creates an engine.
  SyncEngine({
    required this.config,
    required this.store,
    required this.api,
    required this.downloader,
    required this.credentials,
    required this.keys,
    required this.attestation,
    SecretStore? configSecrets,
    SecretStore? sessionSecrets,
    void Function(Map<String, Object?> fields)? onAttestation,
    DateTime Function()? clock,
    this.aead = const DartAead(),
  }) : _clock = clock ?? DateTime.now,
       _configs = configSecrets == null
           ? null
           : SecurityConfigStore(
               configSecrets,
               config.appId,
               config.environment,
             ) {
    _auth = DeviceAuth(
      api: api,
      keys: keys,
      attestation: attestation,
      credentials: credentials,
      appId: config.appId,
      environment: config.environment,
      device: config.device,
      enrolSca: config.enrolSca,
      withRequestKey: config.application?.requestKey ?? false,
      onAttestation: onAttestation,
      clock: _clock,
    );
    gateway = GatewayAgent(
      api: api,
      auth: _auth,
      applications: switch (config.application) {
        final application? => ApplicationCalls(
          security: application,
          appVersion: config.device.hostBuild,
          secrets: configSecrets,
          sessionSecrets: sessionSecrets,
          requestKey: application.requestKey ? _auth.requestKey : null,
          aead: aead,
          clock: _clock,
        ),
        null => null,
      },
      clock: _clock,
    );
    objects = DeviceObjectAccess(api: api, auth: _auth);
    _metadata = MetadataSync(
      api: api,
      store: MetadataStore(store.root, exclusively: store.exclusively),
      keys: config.keys,
      embeddedRoot: config.rootDocument,
      host: api.endpoint.host,
      pins: config.pins,
      appId: config.appId,
      environment: config.environment,
      production: config.production,
      clock: _clock,
    );
    _control = ControlSync(
      api: api,
      metadata: _metadata,
      releases: store,
      documents: ControlDocumentStore(store.root),
      limits: config.verifierLimits,
      channel: config.channel,
      token: _auth.token,
      clock: _clock,
    );
  }

  /// The configuration.
  final SyncConfig config;

  /// The release store.
  final ReleaseStore store;

  /// The API client.
  final PluxApiClient api;

  /// The downloader.
  final Downloader downloader;

  /// Where the device credential is kept.
  final CredentialStore credentials;

  /// The hardware-held device keys (SEC-001).
  final DeviceKeys keys;

  /// The platform's attestation services (SEC-002).
  final Attestation attestation;

  /// The cipher that opens confidential bundles (SEC-053).
  final Aead aead;

  final DateTime Function() _clock;
  late final DeviceAuth _auth;

  /// The device's calls to the gateway, which share its token and DPoP key
  /// (SEC-030).
  late final GatewayAgent gateway;

  /// The device's downloads of stored objects that are not public, which
  /// share its token and DPoP key too (DEP-041, SEC-021).
  late final DeviceObjectAccess objects;
  late final MetadataSync _metadata;
  late final ControlSync _control;
  final SecurityConfigStore? _configs;

  /// The settings in force: the verified stored configuration, or the
  /// built-in defaults when there is none or it no longer verifies
  /// (SEC-182). Null when the engine keeps no configuration.
  Future<SecuritySettings?> loadSettings() async =>
      _settingsOf(await _configs?.read());

  SecuritySettings? _settingsOf(StoredSecurityConfig? stored) =>
      _configs == null
      ? null
      : stored == null
      ? SecuritySettings.builtIn
      : SecuritySettings.fromDocument(stored.document, version: stored.version);

  /// Fetches the signed control document once (SYN-060) and carries out the
  /// forced rollback it orders. Never throws.
  ///
  /// It runs beside a sync, which can wait for minutes for a download, and
  /// never waits for one. The two share the token, the metadata state and
  /// the store's pointer; each changes them in single steps on what is
  /// stored then, and a sync looks again at what it started from before it
  /// accepts a release and before it stages one.
  Future<ControlOutcome> checkControl() => _control.check();

  /// Whether a forced rollback keeps the release [sequence] off this device
  /// (REL-060).
  bool holdsBack(int sequence) => _control.holdsBack(sequence);

  /// Activates the staged release, or drops it when the rollback in force
  /// withdraws it: the device may have stopped between keeping the order and
  /// following it (REL-060). Does nothing when nothing is staged, since a
  /// control check may have dropped it.
  void activate() => store.exclusively(() {
    final staged = store.pointer.staged;
    if (staged == null) return;
    holdsBack(staged) ? store.unstage() : store.activate();
  });

  /// Syncs once, reporting [SyncEvent]s to [emit]. Never throws: a failure
  /// is a [SyncResult] with [SyncOutcome.failed], and the active release
  /// is untouched. The manifest request carries what rollouts may target
  /// this device by: its platform and runtime, and [context] (REL-051).
  Future<SyncResult> run(
    void Function(SyncEvent) emit, {
    SyncContext context = const SyncContext(),
  }) async {
    final r = await _run(emit, DeviceTargeting.of(config.device, context));
    return r.withAssurance(_auth.assurance);
  }

  Future<SyncResult> _run(
    void Function(SyncEvent) emit,
    DeviceTargeting targeting,
  ) async {
    final started = _clock();
    final bytes = _Counter();
    try {
      emit(const SyncChecking());
      _auth.beginSync();
      final token = await _auth.token();
      final pointer = store.pointer;
      final orderBefore = _control.order;
      final active = pointer.active == null
          ? null
          : store.record(pointer.active!);
      final hashes = {
        for (final b in active?.bundles ?? const <RecordBundle>[])
          b.key: b.hash,
      };
      final etag = active == null ? '' : pointer.etag;
      // The configuration the device holds, verified again against the
      // hash stored with it, and its version for the request (SEC-182).
      final stored = await _configs?.read();
      final sentConfig = stored?.version ?? 0;
      var settings = _settingsOf(stored);
      PluxException? configError;
      // An up-to-date check sends the digest of the installed bundles,
      // and the bundles themselves only when the server asks: when the
      // manifest changed, its plan's deltas depend on them (NFR-006).
      Future<ManifestResponse> ask({
        required bool list,
        String? ifNoneMatch,
        int configVersion = -1,
      }) => api.manifest(
        token: token,
        appId: config.appId,
        environment: config.environment,
        channel: config.channel,
        installedSequence: active?.sequence ?? 0,
        installed: {
          if (list)
            for (final MapEntry(:key, :value) in hashes.entries)
              key: 'sha256:$value',
        },
        ifNoneMatch: ifNoneMatch ?? etag,
        installedDigest: list ? const [] : installedDigest(hashes),
        configVersion: configVersion < 0 ? sentConfig : configVersion,
        targeting: targeting,
      );
      var res = await ask(list: etag.isEmpty);
      if (res.installedRequired) {
        res = await ask(list: true);
      }
      if (res.noRelease) {
        // Nothing published yet (SYN-016): a device holding nothing is up to
        // date. The answer is not signed, so it never takes a release away:
        // a device holding one keeps it and the sync fails.
        if (active != null) {
          throw const PluxException(
            PluxErrorCode.rollbackRejected,
            'the server says the channel has no release, but this device holds one',
            details: {'call': 'sync'},
          );
        }
        emit(const SyncUpToDate(null));
        return SyncResult(
          outcome: SyncOutcome.upToDate,
          duration: _clock().difference(started),
          settings: settings,
        );
      }
      if (res.notModified) {
        // The timestamp is looked at on every sync (SEC-050): a server that
        // goes on answering "not modified" cannot hold the device on
        // metadata that has expired.
        await _metadata.checkTimestamp(token);
        emit(SyncUpToDate(pointer.active));
        return SyncResult(
          outcome: SyncOutcome.upToDate,
          sequence: pointer.active,
          duration: _clock().difference(started),
          settings: settings,
        );
      }
      // The metadata chain first (SEC-050): its root, not the app's
      // embedded keys, says who signs the manifest once keys rotate.
      MetadataTrust? trust;
      Future<VerifiedManifest> verify(ManifestResponse r) async {
        trust = await _metadata.verify(token, r);
        return verifyManifest(
          r.signed!,
          [for (final s in r.signatures) DocumentSignature.fromJson(s)],
          VerificationContext(
            keys: trust?.targetsKeys ?? config.keys,
            app: config.appId,
            environment: config.environment,
            channel: config.channel,
            now: _clock(),
            highestAccepted: pointer.highestAccepted,
            runtimeVersion: config.device.runtimeVersion,
            supportsFeature: config.supportsFeature,
          ),
        );
      }

      var m = await verify(res);
      if (_configs != null && m.config != null) {
        ConfigApplied applied = applyConfigUpdate(
          ref: m.config!,
          current: stored,
          sentVersion: sentConfig,
          patch: res.configPatch,
          fullRequired: res.configFullRequired,
        );
        if (applied is ConfigRejected) {
          // Ask once more for the whole configuration, from version 0,
          // and a manifest to match (SEC-182, PLX-6040).
          res = await ask(list: true, ifNoneMatch: '', configVersion: 0);
          m = await verify(res);
          applied = m.config == null
              ? const ConfigCurrent()
              : applyConfigUpdate(
                  ref: m.config!,
                  current: stored,
                  sentVersion: 0,
                  patch: res.configPatch,
                  fullRequired: res.configFullRequired,
                );
        }
        switch (applied) {
          case ConfigCurrent():
            break;
          case ConfigUpdated(:final config):
            try {
              await _configs.write(config);
              settings = _settingsOf(config);
            } on PluxException catch (e) {
              configError = e;
            }
          case ConfigRejected(:final error):
            configError = error;
        }
      }
      // A release an order already withdrew when the sync began is simply not
      // offered to this device; one withdrawn since ends the sync.
      final withdrawn =
          (orderBefore?.withdraws(m.releaseSequence) ?? false) &&
          _control.holdsBack(m.releaseSequence);
      if (!withdrawn) _checkNotWithdrawn(m.releaseSequence);
      final accepted = trust;
      if (accepted != null) _metadata.commit(accepted);
      store.accept(m.releaseSequence, res.etag);
      final control = ControlState(
        sequence: m.releaseSequence,
        killSwitches: m.control.killSwitches,
        appKillSwitch: m.control.appKillSwitch,
        mandatory: m.control.mandatory,
        message: m.control.message,
        ussd: m.ussd,
      );
      if (m.ussdRefused) {
        developer.log(
          'ussd_dial_refused: the manifest of release '
          '${m.releaseSequence} names a string that is not a dial string; '
          'its ussd member is ignored',
          name: 'plux',
        );
      }
      store.writeControl(control);
      final seq = m.releaseSequence;
      if (withdrawn ||
          seq == pointer.active ||
          seq == pointer.staged ||
          seq == pointer.rejected) {
        emit(SyncUpToDate(pointer.active));
        return SyncResult(
          outcome: SyncOutcome.upToDate,
          sequence: pointer.active,
          duration: _clock().difference(started),
          settings: settings,
          configError: configError,
        );
      }
      final served = {for (final b in res.bundles) b.key: b};
      final wanted = <RecordBundle>[
        RecordBundle(
          key: '',
          version: 0,
          hash: hexEncode(m.appBundle.hash),
          features: m.appBundle.requiredFeatures,
        ),
        for (final p in m.plugins)
          RecordBundle(
            key: p.key,
            version: p.version,
            hash: hexEncode(p.bundle.hash),
            features: p.bundle.requiredFeatures,
          ),
      ];
      // Before anything of it is downloaded (SEC-036).
      await gateway.permit({
        for (final w in wanted)
          if (w.key.isNotEmpty) w.key: w.hash,
      });
      final sealed = wanted.any((w) => w.confidential)
          ? await _sealed(res, seq)
          : null;
      final sizes = {for (final b in m.bundles) hexEncode(b.hash): b.size};
      final missing = [
        for (final w in wanted)
          if (!store.hasObject(ObjectKind.bundles, w.hash)) w,
      ];
      var total = missing.fold<int>(0, (n, w) => n + (sizes[w.hash] ?? 0));
      final installed = {
        for (final b in active?.bundles ?? const <RecordBundle>[])
          b.key: b.hash,
      };
      var received = 0;
      void progress(int n) {
        received += n;
        bytes.n += n;
        emit(SyncDownloading(received, total));
      }

      // The app bundle first: its limits set the quota the rest must fit.
      final app = wanted.first;
      final queue = [...missing];
      if (queue.remove(app)) {
        await _obtain(
          app,
          served[app.key],
          installed[app.key],
          sizes[app.hash] ?? 0,
          progress,
        );
      }
      final quota = await _quota(app, sealed);
      if (store.keptUsage() + total > quota) {
        store.collectGarbage();
        throw PluxException(
          PluxErrorCode.diskQuotaExceeded,
          'the release needs ${store.keptUsage() + total} bytes, over the quota of $quota',
        );
      }
      Future<void> worker() async {
        while (queue.isNotEmpty) {
          final w = queue.removeAt(0);
          await _obtain(
            w,
            served[w.key],
            installed[w.key],
            sizes[w.hash] ?? 0,
            progress,
          );
        }
      }

      await Future.wait([
        for (var i = 0; i < downloader.parallelism && i < queue.length; i++)
          worker(),
      ]);
      final (assets, onDemand) = await _obtainAssets(
        wanted,
        quota,
        total,
        (n) => total += n,
        progress,
        sealed,
      );
      // A confidential release is opened once here, on this isolate, so a
      // key or a bundle that does not open never reaches activation.
      for (final w in wanted.where((w) => w.confidential)) {
        await sealed!.plain(w);
      }
      if (accepted != null && !_metadata.holds(accepted)) {
        await verify(res);
        _metadata.commit(trust!);
      }
      final record = ReleaseRecord(
        sequence: seq,
        source: ReleaseSource.sync,
        bundles: wanted,
        assets: assets,
        onDemand: onDemand,
        signed: m.signed,
        signatures: res.signatures,
        killSwitches: control.killSwitches,
        appKillSwitch: control.appKillSwitch,
        message: control.message,
        contentKey: sealed?.envelope,
      );
      // The order is looked up under the lock that a rollback takes too, also
      // one another isolate carries out.
      store.exclusively(() {
        _checkNotWithdrawn(seq);
        store.stage(record);
      });
      store.collectGarbage();
      emit(SyncStaged(seq, mandatory: control.mandatory));
      return SyncResult(
        outcome: SyncOutcome.staged,
        sequence: seq,
        duration: _clock().difference(started),
        bytes: bytes.n,
        fullBytes: total,
        pluginsUpdated: missing.where((w) => w.key.isNotEmpty).length,
        settings: settings,
        configError: configError,
      );
    } on PluxException catch (e) {
      return _failed(emit, e, started, bytes.n);
    } on ApiError catch (e) {
      return _failed(emit, _refusal(e), started, bytes.n);
    } on DownloadFailed catch (e) {
      return _failed(
        emit,
        PluxException(PluxErrorCode.syncFailed, '$e'),
        started,
        bytes.n,
      );
    } on FileSystemException catch (e) {
      return _failed(
        emit,
        PluxException(PluxErrorCode.syncFailed, 'storage: ${e.message}'),
        started,
        bytes.n,
      );
    } on Object catch (e) {
      // An unexpected failure must not end the sync isolate: its loop would
      // stop answering settle and close, and every later call. Only the
      // type is named, since nothing the message says is known to be free
      // of request content (SCH-012).
      return _failed(
        emit,
        PluxException(
          PluxErrorCode.syncFailed,
          'the sync failed: ${e.runtimeType}',
        ),
        started,
        bytes.n,
      );
    }
  }

  /// Ends the sync of release [sequence] when a forced rollback withdrew it
  /// after the sync began: the device must not leave the release it is on
  /// for one it was fetching before (SYN-060, REL-006). What was downloaded
  /// stays for a later sync.
  void _checkNotWithdrawn(int sequence) {
    if (!_control.holdsBack(sequence)) return;
    throw PluxException(
      PluxErrorCode.syncFailed,
      'release $sequence was not staged: a rollback was ordered while it was '
      'fetched',
      details: {
        'sequence': '$sequence',
        'cause': PluxErrorCode.forcedRollbackApplied.id,
      },
    );
  }

  /// The failure of an API call: a refusal for assurance (`PLX-6002`) or a
  /// revoked device (`PLX-6006`) keeps its own code, so the app can tell
  /// them from a network failure; others are sync failures.
  PluxException _refusal(ApiError e) {
    final code = e.plxCode;
    for (final c in [
      PluxErrorCode.assuranceInsufficient,
      PluxErrorCode.deviceRevoked,
    ]) {
      if (code == c.code) {
        _auth.lowerAssurance();
        return PluxException(
          c,
          e.message,
          details: {'call': 'sync', 'status': '${e.status}', 'code': e.code},
        );
      }
    }
    return e.toException('sync');
  }

  SyncResult _failed(
    void Function(SyncEvent) emit,
    PluxException e,
    DateTime started,
    int bytes,
  ) {
    emit(SyncFailed(e));
    return SyncResult(
      outcome: SyncOutcome.failed,
      duration: _clock().difference(started),
      bytes: bytes,
      error: e,
    );
  }

  /// Downloads the asset files the release's bundles index that the
  /// store lacks, one file per asset as this device prefers it (AST-001),
  /// each checked against the SHA-256 its signed bundle lists; returns the
  /// files the release uses and, apart, those it delivers on demand, which
  /// no sync downloads (AST-005). The files of a confidential release are
  /// served to a device only, so they are asked for as this device at once
  /// (SEC-053); any other release's first without credentials, and as this
  /// device when they are not public (DEP-041). [bundleBytes] were already
  /// counted against [quota]; [planned] learns the bytes the assets add to
  /// the download.
  Future<(List<String>, List<String>)> _obtainAssets(
    List<RecordBundle> bundles,
    int quota,
    int bundleBytes,
    void Function(int) planned,
    void Function(int) progress,
    _Sealed? sealed,
  ) async {
    final sizes = <String, int>{};
    final preferred = <String>{};
    final onDemand = <String>{};
    for (final b in bundles) {
      final Uint8List? plain = b.confidential ? await sealed!.plain(b) : null;
      final file = plain == null
          ? MappedFile.open(store.objectPath(ObjectKind.bundles, b.hash))
          : null;
      try {
        for (final a in assetsOf(BundleContainer.parse(plain ?? file!.bytes))) {
          // A file delivered on demand is fetched when a widget shows it,
          // never with the release (AST-005, ADR-0122).
          if (a.onDemand) {
            onDemand.addAll(onDemandFiles(a, config.assets));
            continue;
          }
          final files = preferredFiles(a, config.assets);
          if (files.isEmpty) continue;
          sizes[files.first] = fileSize(a, files.first);
          // The files for the release's other locales (I18N-012), each
          // verified like the default file; the device's locale comes first.
          for (final f in a.localeFiles ?? const <fbs.AssetLocaleFile>[]) {
            final h = hexEncode(f.hash ?? const []);
            if (h.isEmpty) continue;
            sizes[h] = f.size;
            final tag = f.tag ?? '';
            if (tag == config.locale || config.locale.startsWith('$tag-')) {
              preferred.add(h);
            }
          }
        }
      } finally {
        file?.release();
      }
    }
    final missing =
        [
          for (final h in sizes.keys)
            if (!store.hasObject(ObjectKind.assets, h)) h,
        ]..sort((a, b) {
          final pa = preferred.contains(a), pb = preferred.contains(b);
          return pa == pb ? a.compareTo(b) : (pa ? -1 : 1);
        });
    final needed = missing.fold<int>(0, (n, h) => n + sizes[h]!);
    if (store.keptUsage() + bundleBytes + needed > quota) {
      throw PluxException(
        PluxErrorCode.diskQuotaExceeded,
        'the release and its assets need ${store.keptUsage() + bundleBytes + needed} bytes, over the quota of $quota',
      );
    }
    planned(needed);
    final confidential = bundles.any((b) => b.confidential);
    final queue = [...missing];
    Future<void> worker() async {
      while (queue.isNotEmpty) {
        final h = queue.removeAt(0);
        final part = store.partPath('asset-$h');
        final object = (kind: ObjectKind.assets, hash: h);
        await downloader.fetch(
          confidential
              ? Download.asDevice(object, part, expectedSize: sizes[h])
              : Download(
                  api.objectUrl(ObjectKind.assets, h),
                  part,
                  expectedSize: sizes[h],
                  object: object,
                ),
          onBytes: progress,
          device: objects,
        );
        final got = sha256.convert(File(part).readAsBytesSync()).toString();
        if (got != h) {
          File(part).deleteSync();
          throw PluxException(
            PluxErrorCode.assetHashMismatch,
            'asset file $h arrived as $got',
          );
        }
        store.commitObject(ObjectKind.assets, h, part);
      }
    }

    await Future.wait([
      for (var i = 0; i < downloader.parallelism && i < missing.length; i++)
        worker(),
    ]);
    return (sizes.keys.toList()..sort(), onDemand.toList()..sort());
  }

  /// A device token for other calls between syncs, such as telemetry: the
  /// held one while it is valid for at least thirty seconds, otherwise a
  /// new one.
  Future<DeviceToken> recentToken() => _auth.token();

  /// Forgets the held token, after the server refused it.
  void forgetToken(DeviceToken? refused) => _auth.forgetToken(refused);

  /// Re-attests the device's key now, after a risk signal (SEC-006).
  Future<void> reattest() => _auth.reattestNow();

  /// The report that release [sequence] is active, for a telemetry upload
  /// to carry (SEC-142); null before the device is registered.
  Future<Map<String, Object?>?> installedReport(
    int sequence,
    InstalledContext context,
  ) async {
    final credential = await credentials.read();
    if (credential == null) return null;
    return PluxApiClient.installedReport(
      credential.deviceId,
      sequence,
      context,
    );
  }

  ({PluxPushToken? token})? _pushToken;

  /// Has the server hold [token] for the silent push that asks for a control
  /// check (SYN-060); null deletes the one it holds.
  Future<void> setPushToken(PluxPushToken? token) {
    _pushToken = (token: token);
    return sendPushToken();
  }

  /// Sends the push token that waits, if any. It waits for the device's
  /// registration, which the first sync makes, and for a server that can be
  /// reached; one the server refuses, as with silent push off, is dropped.
  Future<void> sendPushToken() async {
    final waiting = _pushToken;
    if (waiting == null) return;
    var done = false;
    try {
      if (await credentials.read() == null) return;
      await api.setPushToken(await _auth.token(), waiting.token);
      done = true;
    } on ApiError catch (e) {
      done =
          e.status >= 400 &&
          e.status < 500 &&
          !const {401, 408, 429}.contains(e.status);
    } on Exception {
      // Kept for the next sync.
    }
    if (done && identical(_pushToken, waiting)) _pushToken = null;
  }

  /// Tells the server, on its own, that release [sequence] is the one this device runs,
  /// with what the user saw it in ([context], SEC-142). The report is
  /// best effort: a device that cannot reach the server, or has no
  /// credential yet, loses it, and the next activation sends another.
  Future<void> reportInstalled(int sequence, InstalledContext context) async {
    try {
      final credential = await credentials.read();
      if (credential == null) return;
      await api.reportInstalled(
        await _auth.token(),
        credential.deviceId,
        sequence,
        context: context,
      );
    } on Exception {
      // Not reported; the sync itself is unaffected.
    }
  }

  /// Obtains one bundle: by its delta when the plan offers one against
  /// the bundle this device holds, else — or when the delta is not served
  /// to it, or the rebuilt bundle is not the signed one — as the full bundle
  /// (SYN-011). The full bundle comes from the plan's URL without
  /// credentials; when that answers 404 it is asked for by its signed hash
  /// from the configured server, as this device (DEP-041).
  Future<void> _obtain(
    RecordBundle w,
    ServedBundle? step,
    String? installed,
    int size,
    void Function(int) progress,
  ) async {
    if (step == null || step.hash != 'sha256:${w.hash}') {
      throw PluxException(
        PluxErrorCode.syncFailed,
        'the server sent no plan for ${w.key.isEmpty ? 'the app bundle' : w.key}',
      );
    }
    final hash = hexDecode(w.hash);
    // Ciphertext does not diff: a confidential bundle is always the whole
    // download (ADR-0055).
    final canPatch =
        !w.confidential &&
        step.action == 'delta' &&
        step.stepUrl != null &&
        installed != null &&
        step.from == 'sha256:$installed' &&
        store.hasObject(ObjectKind.bundles, installed);
    if (canPatch) {
      final part = store.partPath('delta-${w.hash}');
      try {
        await downloader.fetch(
          Download(step.stepUrl!, part, expectedSize: step.stepSize),
          onBytes: progress,
        );
        final base = MappedFile.open(
          store.objectPath(ObjectKind.bundles, installed),
        );
        final Uint8List rebuilt;
        try {
          rebuilt = applyDelta(
            base.bytes,
            File(part).readAsBytesSync(),
            config.maxBundleSize,
          );
        } finally {
          base.release();
        }
        _verify(rebuilt, hash, fromDelta: true);
        store.writeObject(ObjectKind.bundles, w.hash, rebuilt);
        return;
      } on PluxException catch (e) {
        if (e.code != PluxErrorCode.patchHashMismatch &&
            e.code != PluxErrorCode.deltaMalformed &&
            e.code != PluxErrorCode.bundleMalformed &&
            e.code != PluxErrorCode.sectionHashMismatch &&
            e.code != PluxErrorCode.sectionVerificationFailed) {
          rethrow;
        }
        // Discard the result and fall back to the full bundle, once.
      } on DownloadFailed catch (e) {
        // A delta is served while its release is public, and to no device
        // otherwise: the full bundle then takes its place.
        if (!e.notFound) rethrow;
      } finally {
        final f = File(part);
        if (f.existsSync()) f.deleteSync();
      }
    }
    final part = store.partPath('bundle-${w.hash}');
    await downloader.fetch(
      Download(
        step.url,
        part,
        expectedSize: size,
        object: (kind: ObjectKind.bundles, hash: w.hash),
      ),
      onBytes: progress,
      device: objects,
    );
    try {
      final file = File(part);
      if (file.lengthSync() > config.maxBundleSize) {
        throw PluxException(
          PluxErrorCode.bundleMalformed,
          'the bundle exceeds ${config.maxBundleSize} bytes',
        );
      }
      if (w.confidential) {
        // Signature and hashes over the ciphertext, nothing decrypted yet
        // (SEC-052).
        verifyConfidentialBundle(file.readAsBytesSync(), hash);
      } else {
        _verify(file.readAsBytesSync(), hash);
      }
    } on PluxException {
      final f = File(part);
      if (f.existsSync()) f.deleteSync();
      rethrow;
    }
    store.commitObject(ObjectKind.bundles, w.hash, part);
  }

  /// The disk quota of the release whose app bundle is [app] (SYN-012,
  /// LIM-004): the `device.diskQuota` its signed app bundle carries, or the
  /// registry's default, within the host's cap. The stored bundle is
  /// verified again before its limits are read — a confidential one is
  /// opened in memory — and one that fails is deleted, so the next sync
  /// downloads it again.
  Future<int> _quota(RecordBundle app, _Sealed? sealed) async {
    var quota = PluxLimit.deviceDiskQuota.defaultValue;
    final path = store.objectPath(ObjectKind.bundles, app.hash);
    try {
      final BundleContainer bundle;
      MappedFile? file;
      if (app.confidential) {
        bundle = BundleContainer.parse(await sealed!.plain(app));
      } else {
        file = MappedFile.open(path);
        bundle = _verify(file.bytes, hexDecode(app.hash));
      }
      try {
        final meta = fbs.Meta(bundle.ofKind(SectionKind.meta).single.data);
        for (final l in meta.limits ?? const <fbs.Limit>[]) {
          if (l.key == PluxLimit.deviceDiskQuota.key) quota = l.value;
        }
      } finally {
        file?.release();
      }
    } on PluxException {
      File(path).deleteSync();
      rethrow;
    }
    return math.min(quota, config.diskQuota);
  }

  /// The opened content key of a confidential release, once per sync.
  Future<_Sealed> _sealed(ManifestResponse res, int sequence) async {
    final key = res.contentKey;
    if (key == null) {
      throw const PluxException(
        PluxErrorCode.confidentialKeyUnavailable,
        'the server sent no content key for a confidential release',
      );
    }
    final id = (await credentials.read())?.deviceId;
    if (id == null) {
      throw const PluxException(
        PluxErrorCode.confidentialKeyUnavailable,
        'the device has no registration to unwrap a content key for',
      );
    }
    final envelope = WrappedContentKey(
      ephemeralPublicKey: key.ephemeralPublicKey,
      wrappedKey: key.wrappedKey,
      deviceId: id,
      app: config.appId,
      environment: config.environment,
    );
    return _Sealed(this, envelope, sequence);
  }

  BundleContainer _verify(
    Uint8List data,
    Uint8List hash, {
    bool fromDelta = false,
  }) => verifyBundle(
    data,
    hash,
    limits: config.verifierLimits,
    supportsFeature: config.supportsFeature,
    fromDelta: fromDelta,
  );
}

final class _Counter {
  int n = 0;
}

/// The confidential bundles of one sync, opened in memory on first use: the
/// content key is unwrapped once, each bundle is decrypted once on a
/// background isolate after its hashes matched the signed ones, and the plain
/// container then passes the full verifier. Nothing is written to disk.
final class _Sealed {
  _Sealed(this._engine, this.envelope, this._sequence);

  final SyncEngine _engine;

  /// The wrapped key, as the record keeps it.
  final WrappedContentKey envelope;
  final int _sequence;
  Uint8List? _key;
  final Map<String, Uint8List> _plain = {};

  /// The verified plain container of [w].
  Future<Uint8List> plain(RecordBundle w) async {
    final have = _plain[w.hash];
    if (have != null) return have;
    final key = _key ??= await unwrapContentKey(
      envelope,
      keys: _engine.keys,
      alias: agreementKeyAlias(
        _engine.config.appId,
        _engine.config.environment,
      ),
      sequence: _sequence,
    );
    final opened = await decryptBundleFile(
      _engine.store.objectPath(ObjectKind.bundles, w.hash),
      hexDecode(w.hash),
      key,
      aead: _engine.aead,
    );
    _engine._verify(
      opened,
      bundleHash(opened, BundleContainer.parse(opened).sections.length),
    );
    return _plain[w.hash] = opened;
  }
}
