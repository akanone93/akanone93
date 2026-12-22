// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// Verification and hot apply of dev bundles (`DEV-010`, `SEC-052`,
/// `SEC-056`, ADR-0087, ADR-0089).
///
/// A dev bundle is a mini release: a manifest signed with a development key
/// and the bundles it names. [DevOverlayApplier] verifies it under the
/// development keys the host pinned, in the order of every release —
/// manifest signature first, then the fields, then each bundle against the
/// hash the manifest names — before it parses anything beyond a container
/// header (`SEC-052`). It writes the verified bundles to a **session
/// overlay**, a release store of its own at `<storeRoot>/dev-session` with
/// its own sequence space, and never to the production store. Then it opens
/// the overlay release as the active one, so the pages re-render, and resets
/// only the state scopes the compiler marked incompatible.
///
/// Wire form used here, since the frame carries opaque bytes:
///
/// - [DevBundle.manifest] is a UTF-8 JSON object
///   `{"signed": "(base64 of the canonical manifest)", "signatures":
///   [{"keyid", "alg", "sig"}]}`, the pair a release manifest also travels
///   as.
/// - [DevBundle.sections] maps `sha256:` plus hex bundle hashes to whole bundle
///   containers. A bundle the manifest names and the frame leaves out must
///   be one the previous release (the overlay, or the production release)
///   already holds: that is what makes the overlay one over the active
///   release.
///
/// The overlay release brings its own asset files (ADR-0117): those the
/// verified bundles index, downloaded by hash from the server's object route
/// as the device paired with the session (`DEP-041`), and checked against
/// the size and SHA-256 the signed bundles list, as a release's sync does; a
/// dev session needs no published release.
///
/// A host that keeps its dev bundles — the Plux Dev app, through [DevKeep]
/// — keeps the last applied set after the session, sealed, and opens it
/// again without Studio after verifying it once more (`DEV-004`, ADR-0118);
/// any other host discards the overlay when the session ends.
///
/// The hashing, writing and downloading run on a background isolate
/// (layering rule L-6), which asks this one for the credentials of each
/// request and never holds the device's token or key.
/// Everything here sits behind [kPluxDevtools].
library;

import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:isolate';

import 'package:crypto/crypto.dart' show sha256;
import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart'
    show BackgroundIsolateBinaryMessenger, RootIsolateToken;
import 'package:http/http.dart' as http;
import 'package:plux_flutter/src/assets/assets.dart';
import 'package:plux_flutter/src/bundle/container.dart';
import 'package:plux_flutter/src/bundle/fbs/bundle_fbs_generated.dart' as fbs;
import 'package:plux_flutter/src/control/live_control.dart';
import 'package:plux_flutter/src/core/active_release.dart';
import 'package:plux_flutter/src/devtools_api/dev_kept.dart';
import 'package:plux_flutter/src/devtools_api/dev_objects.dart';
import 'package:plux_flutter/src/devtools_api/dev_page_state.dart'
    show devPageScopes;
import 'package:plux_flutter/src/devtools_api/dev_session.dart';
import 'package:plux_flutter/src/errors/plux_exception.dart';
import 'package:plux_flutter/src/experiments/targeting.dart';
import 'package:plux_flutter/src/render/values.dart' show uuidString;
import 'package:plux_flutter/src/schema/limits.g.dart';
import 'package:plux_flutter/src/store/kv_store.dart' show SecretStore;
import 'package:plux_flutter/src/store/release_record.dart';
import 'package:plux_flutter/src/store/release_store.dart';
import 'package:plux_flutter/src/sync/api_client.dart' show ApiError;
import 'package:plux_flutter/src/sync/downloader.dart';
import 'package:plux_flutter/src/sync/object_access.dart';
import 'package:plux_flutter/src/verify/bundle_verifier.dart';
import 'package:plux_flutter/src/verify/jcs.dart';
import 'package:plux_flutter/src/verify/manifest.dart';

export 'package:plux_flutter/src/devtools_api/dev_kept.dart'
    show devOverlayDirectory;

/// The largest dev manifest envelope accepted, in bytes.
const int _maxEnvelopeBytes = 2 << 20;

/// Resets the state [scopes] of the page [pageId], each `page.<entry>`, to
/// the defaults of the release now active.
typedef DevScopeReset = FutureOr<void> Function(
  String pageId,
  List<String> scopes,
);

/// What a host that keeps its dev bundles after the session gives the
/// applier (`DEV-004`, ADR-0118): the Plux Dev app does; a host app's debug
/// build does not, so its production release shows again.
@immutable
final class DevKeep {
  /// Creates the setting.
  const DevKeep({
    required this.name,
    required this.secrets,
    required this.keyName,
  });

  /// The app's name, for the list of kept apps.
  final String name;

  /// The platform's secret store, which holds the kept set's data key.
  final SecretStore secrets;

  /// The name of that secret (`devKeptKeyName`).
  final String keyName;
}

/// Verifies dev bundles against the pinned development keys and applies
/// them, hot, to a session overlay (`DEV-010`).
final class DevOverlayApplier implements DevBundleApplier {
  /// Creates an applier over the store at [storeRoot], whose production
  /// release is shown through [active]. [devRootKeys] are the development
  /// keys the host pinned — never the production ones — and sign dev
  /// manifests directly with the `targets` role. [reloadProduction] opens
  /// the production store's active release into [active] again, as the
  /// runtime does after an activation; [resetScopes] resets state, and
  /// [hotApplied] hears of each release a dev bundle becomes before it is
  /// active.
  DevOverlayApplier({
    required this.storeRoot,
    required this.active,
    required this.app,
    required this.environment,
    required this.channel,
    required this.devRootKeys,
    required this.limits,
    required this.httpClient,
    required this.objects,
    required this.supportsFeature,
    required this.runtimeVersion,
    required this.reloadProduction,
    required this.resetScopes,
    this.hotApplied,
    this.assets = AssetDevice.plain,
    this.downloadParallelism = 4,
    this.diskQuota,
    this.rootIsolateToken,
    this.report,
    this.live,
    this.facts,
    this.keep,
    DateTime Function()? clock,
  }) : _clock = clock ?? DateTime.now {
    if (!kPluxDevtools) {
      throw StateError('the dev channel is not compiled into this build');
    }
  }

  /// The production store's directory.
  final String storeRoot;

  /// The release pages render from, the runtime's.
  final ValueNotifier<ActiveRelease?> active;

  /// The configured app, environment and channel a dev manifest must name.
  final String app;

  /// See [app].
  final String environment;

  /// See [app].
  final String channel;

  /// The development keys the host pinned.
  final List<TrustedKey> devRootKeys;

  /// The verifier's limits from the registry (LIM-001).
  final VerifierLimits limits;

  /// Makes the client asset files are downloaded with, on the background
  /// isolate: the runtime's, as for a release's sync (ADR-0117).
  final http.Client Function() httpClient;

  /// The credentials of the paired device, which every download of a file
  /// the dev bundles index carries: a draft's files are served to no one
  /// else (ADR-0117, `DEP-041`). They are used on this isolate.
  final ObjectAccess objects;

  /// Which file of each asset this device uses, as for a release.
  final AssetDevice assets;

  /// How many asset files download at once.
  final int downloadParallelism;

  /// The host's cap on the store's size (`PluxConfig.diskQuota`); the
  /// quota in effect is the dev app bundle's `device.diskQuota` within it.
  final int? diskQuota;

  /// Lets the background isolate reach platform channels, which a platform
  /// HTTP client may use; null when there is no platform (tests).
  final RootIsolateToken? rootIsolateToken;

  /// Whether this runtime supports a required feature (BND-008).
  final bool Function(String feature) supportsFeature;

  /// This runtime's version.
  final String runtimeVersion;

  /// Re-opens the production store's active release into [active].
  final Future<void> Function() reloadProduction;

  /// Resets the state scopes of a page.
  final DevScopeReset resetScopes;

  /// Called with the release of each applied bundle, before [active] shows
  /// it, and with null when the session is over.
  final void Function(ActiveRelease? release)? hotApplied;

  /// Receives problems of the overlay release.
  final void Function(PluxException error)? report;

  /// The control document in force, for the overlay release.
  final LiveControl Function()? live;

  /// The targeting facts, for the overlay release.
  final TargetingFacts Function()? facts;

  /// How the last applied set is kept after the session, or null when the
  /// overlay is discarded then (ADR-0118).
  final DevKeep? keep;

  final DateTime Function() _clock;

  String get _overlayRoot => '$storeRoot/$devOverlayDirectory';

  ActiveRelease? _production;
  ActiveRelease? _overlay;
  ActiveRelease? _kept;
  DateTime? _receivedAt;
  int _highest = 0;
  bool _started = false;

  /// The scopes the frames since the last applied bundle named, by page: a
  /// frame says what changed since the one before it, so when this device
  /// refuses one, the next that applies brings that change without naming
  /// it.
  final Map<String, Set<String>> _incompatible = {};
  Future<void> _tail = Future<void>.value();
  DownloadWaits _waits = DownloadWaits();

  @override
  Future<DevApplyResult> apply(DevBundle bundle) {
    final done = Completer<DevApplyResult>();
    _tail = _tail.then((_) async {
      DevApplyResult? result;
      try {
        result = await _apply(bundle);
        done.complete(result);
      } on Object catch (e, s) {
        done.completeError(e, s);
      }
      // Kept once its result is reported, off the edit-to-device path, and
      // before the next bundle is applied (ADR-0118).
      if (keep != null && result != null && !result.refused) {
        await _keepLatest(bundle.manifest);
      }
    });
    return done.future;
  }

  Future<DevApplyResult> _apply(DevBundle bundle) async {
    for (final e in bundle.incompatibleScopes.entries) {
      (_incompatible[e.key] ??= {}).addAll(e.value);
    }
    final now = _clock();
    final access = DevObjectServer(objects, _waits);
    final job = _Job(
      manifest: bundle.manifest,
      sections: bundle.sections,
      keys: devRootKeys,
      app: app,
      environment: environment,
      channel: channel,
      now: now,
      runtimeVersion: runtimeVersion,
      highest: _highest,
      sequence: bundle.sequence,
      limits: limits,
      sourceRoot: _started ? _overlayRoot : storeRoot,
      overlayRoot: _overlayRoot,
      productionRoot: storeRoot,
      fresh: !_started,
      keeps: keep != null,
      fetch: _AssetFetch(
        httpClient: httpClient,
        access: access.port,
        device: assets,
        parallelism: downloadParallelism,
        diskQuota: diskQuota ?? PluxLimit.deviceDiskQuota.max,
        rootIsolateToken: rootIsolateToken,
      ),
    );
    final _Staged staged;
    try {
      staged = await Isolate.run(() => _verifyAndWrite(job));
    } on PluxException catch (e) {
      _discardUnreferenced();
      return DevApplyResult(error: _refusal(e));
    } finally {
      access.close();
    }
    for (final f in staged.features) {
      if (!supportsFeature(f)) {
        _discardUnreferenced();
        return DevApplyResult(
          error: PluxException(
            PluxErrorCode.unsupportedRequiredFeature,
            'the dev bundle requires $f',
            details: {'feature': f},
          ),
        );
      }
    }
    final overlay = ReleaseStore.open(_overlayRoot)
      ..installBaseline(staged.record)
      ..collectGarbage();
    final ActiveRelease release;
    try {
      release = ActiveRelease.open(
        overlay,
        staged.record,
        limits,
        report: report,
        live: live,
        facts: facts,
      );
    } on PluxException catch (e) {
      return DevApplyResult(error: e);
    }
    _started = true;
    _highest = bundle.sequence;
    _receivedAt = now;
    final previous = active.value;
    _production ??= previous;
    // The frame is not signed as the bundle is: a scope that no version of
    // the page declares is not one, and is ignored.
    final resets = <String, List<String>>{
      for (final MapEntry(key: page, value: scopes) in _incompatible.entries)
        page: scopes.intersection({
          ...devPageScopes(release, page),
          if (previous != null) ...devPageScopes(previous, page),
        }).toList(),
    };
    _incompatible.clear();
    if (_overlay != null) _overlay!.retire();
    _overlay = release;
    hotApplied?.call(release);
    active.value = release;
    final reset = <String>[];
    for (final MapEntry(key: page, value: scopes) in resets.entries) {
      if (scopes.isEmpty) continue;
      await resetScopes(page, scopes);
      reset.addAll([for (final s in scopes) '$page/$s']);
    }
    return DevApplyResult(
      pagesApplied: staged.pages,
      scopesReset: reset,
      error: reset.isEmpty
          ? null
          : PluxException(
              PluxErrorCode.hotApplyRefused,
              'state of ${reset.length} scope(s) was reset: its schema changed',
              details: {'scopes': reset.join(',')},
            ),
    );
  }

  @override
  Future<void> discard() async {
    // The session is over: a frame whose downloads wait for the device's
    // allowance is given up rather than waited for.
    _waits.cancel();
    await _tail;
    _waits = DownloadWaits();
    if (keep != null) return _closeLive();
    final production = _production;
    final overlay = _overlay;
    _production = null;
    _overlay = null;
    _started = false;
    _highest = 0;
    _incompatible.clear();
    hotApplied?.call(null);
    if (overlay != null) await reloadProduction();
    production?.retire();
    final dir = Directory(_overlayRoot);
    if (dir.existsSync()) dir.deleteSync(recursive: true);
  }

  /// Opens the kept set, verified again under [devRootKeys], as the release
  /// pages render from (`DEV-004`, `SEC-052`): the app as the last session
  /// left it, without Studio. Null when nothing is kept. A set that does not
  /// open or verify is deleted and refused (`PLX-9230`); one that needs a
  /// feature or runtime this build lacks is refused and kept.
  Future<PluxKeptDevApp?> openKept() {
    final done = Completer<PluxKeptDevApp?>();
    _tail = _tail.then((_) async {
      try {
        final live = _overlay != null;
        final opened = await _openKept();
        // Plain bundles a session left behind (the app was stopped while
        // live) go: only the sealed set stays.
        if (opened != null && !live) _deletePlainBundles();
        done.complete(opened);
      } on Object catch (e, s) {
        done.completeError(e, s);
      }
    });
    return done.future;
  }

  /// The session is over, in a host that keeps (ADR-0118): what it sent
  /// last shows on, from the kept set decrypted into memory, and the
  /// overlay's plain bundles are deleted. If the set cannot be kept or
  /// opened, the overlay stays as it is.
  Future<void> _closeLive() async {
    _started = false;
    _highest = 0;
    _incompatible.clear();
    hotApplied?.call(null);
    if (_overlay == null) return;
    try {
      if (await _openKept() == null) return;
    } on PluxException catch (e) {
      report?.call(e);
      return;
    }
    _deletePlainBundles();
  }

  Future<PluxKeptDevApp?> _openKept() async {
    final keep = this.keep;
    if (keep == null) throw StateError('this applier keeps no dev bundles');
    final job = _OpenJob(
      overlayRoot: _overlayRoot,
      key: await devKeptKey(keep.secrets, keep.keyName, create: false),
      keys: devRootKeys,
      app: app,
      environment: environment,
      channel: channel,
      name: keep.name,
      runtimeVersion: runtimeVersion,
      limits: limits,
      device: assets,
    );
    final _Opened? opened;
    try {
      opened = await Isolate.run(() => _openAndVerify(job));
    } on PluxException catch (e) {
      if (e.code != PluxErrorCode.unsupportedRequiredFeature) {
        deleteDevKept(_overlayRoot);
      }
      throw _refusal(e);
    }
    if (opened == null) return null;
    for (final f in opened.features) {
      if (!supportsFeature(f)) {
        throw PluxException(
          PluxErrorCode.unsupportedRequiredFeature,
          'the kept dev bundle requires $f',
          details: {'feature': f},
        );
      }
    }
    final ActiveRelease release;
    try {
      release = ActiveRelease.open(
        ReleaseStore.open(_overlayRoot),
        opened.record,
        limits,
        decrypted: opened.plain,
        report: report,
        live: live,
        facts: facts,
      );
    } on PluxException catch (e) {
      deleteDevKept(_overlayRoot);
      throw _refusal(e);
    }
    final previous = active.value;
    active.value = release;
    for (final r in {previous, _overlay, _kept, _production}) {
      if (r != null && !identical(r, release)) r.retire();
    }
    _overlay = null;
    _production = null;
    _kept = release;
    return opened.about;
  }

  /// Seals the overlay release just applied into the kept set (ADR-0118).
  /// A failure is reported and leaves the previous kept set.
  Future<void> _keepLatest(Uint8List envelope) async {
    final keep = this.keep!;
    final overlay = _overlay;
    final received = _receivedAt;
    if (overlay == null || received == null) return;
    try {
      final key = await devKeptKey(keep.secrets, keep.keyName, create: true);
      final write = DevKeptWrite(
        overlayRoot: _overlayRoot,
        key: key!,
        about: PluxKeptDevApp(
          appId: app,
          environment: environment,
          channel: channel,
          name: keep.name,
          sequence: overlay.sequence,
          updatedAt: _clock(),
        ),
        envelope: envelope,
        receivedAt: received,
        bundles: [for (final b in overlay.record.bundles) b.hash],
      );
      await Isolate.run(() => writeDevKept(write));
    } on PluxException catch (e) {
      report?.call(e);
    } on Object catch (e) {
      report?.call(
        PluxException(
          PluxErrorCode.syncFailed,
          'the dev bundles could not be kept on this phone: $e',
        ),
      );
    }
  }

  void _deletePlainBundles() {
    final dir = Directory('$_overlayRoot/objects/bundles');
    if (!dir.existsSync()) return;
    for (final f in dir.listSync().whereType<File>()) {
      try {
        f.deleteSync();
      } on FileSystemException {
        // In use or gone: the next close or open retries.
      }
    }
  }

  void _discardUnreferenced() {
    if (Directory(_overlayRoot).existsSync()) {
      ReleaseStore.open(_overlayRoot).collectGarbage();
    }
  }

  /// A verification failure is `PLX-9230`; a lack of storage or of a
  /// feature, and an asset file that did not arrive or did not match its
  /// hash, keep their own codes.
  static PluxException _refusal(PluxException e) =>
      e.code == PluxErrorCode.diskQuotaExceeded ||
          e.code == PluxErrorCode.unsupportedRequiredFeature ||
          e.code == PluxErrorCode.assetHashMismatch ||
          e.code == PluxErrorCode.syncFailed
      ? e
      : PluxException(
          PluxErrorCode.devBundleSignatureInvalid,
          e.message,
          details: {...e.details, 'cause': e.code.id},
        );
}

/// What the background isolate needs; every field can be sent.
final class _Job {
  const _Job({
    required this.manifest,
    required this.sections,
    required this.keys,
    required this.app,
    required this.environment,
    required this.channel,
    required this.now,
    required this.runtimeVersion,
    required this.highest,
    required this.sequence,
    required this.limits,
    required this.sourceRoot,
    required this.overlayRoot,
    required this.productionRoot,
    required this.fresh,
    required this.keeps,
    required this.fetch,
  });

  final Uint8List manifest;
  final Map<String, Uint8List> sections;
  final List<TrustedKey> keys;
  final String app;
  final String environment;
  final String channel;
  final DateTime now;
  final String runtimeVersion;
  final int highest;
  final int sequence;
  final VerifierLimits limits;
  final String sourceRoot;
  final String overlayRoot;
  final String productionRoot;
  final bool fresh;

  /// Whether the host keeps its dev bundles: a fresh session then leaves the
  /// kept set, and the overlay release it names, in place until the new set
  /// replaces them, and the kept set counts against the quota (ADR-0118).
  final bool keeps;
  final _AssetFetch fetch;
}

/// How the background isolate obtains asset files; every field can be sent.
final class _AssetFetch {
  const _AssetFetch({
    required this.httpClient,
    required this.access,
    required this.device,
    required this.parallelism,
    required this.diskQuota,
    required this.rootIsolateToken,
  });

  final http.Client Function() httpClient;

  /// The [DevObjectServer] that authenticates each request.
  final SendPort access;
  final AssetDevice device;
  final int parallelism;
  final int diskQuota;
  final RootIsolateToken? rootIsolateToken;
}

/// What the isolate verified and stored.
final class _Staged {
  const _Staged(this.record, this.features, this.pages);

  final ReleaseRecord record;
  final Set<String> features;
  final List<String> pages;
}

PluxException _invalid(String message) =>
    PluxException(PluxErrorCode.manifestSignatureInvalid, message);

/// The bundles [manifest] names, by `sha256:` reference: their plugin key
/// (empty for the app bundle), version and reference.
Map<String, (String, int, BundleRef)> _named(VerifiedManifest manifest) {
  final named = <String, (String, int, BundleRef)>{
    manifest.appBundle.hashRef: ('', 0, manifest.appBundle),
  };
  for (final p in manifest.plugins) {
    named[p.bundle.hashRef] = (p.key, p.version, p.bundle);
  }
  if (named.length != 1 + manifest.plugins.length) {
    throw _invalid('the manifest names a bundle twice');
  }
  return named;
}

/// Checks [data], the bundle [ref] of plugin [key], against the size and
/// hash the manifest names and with the FlatBuffers verifier (`SEC-052`),
/// and returns its record entry and container.
(RecordBundle, BundleContainer) _checked(
  Uint8List data,
  String ref,
  String key,
  int version,
  BundleRef b,
  VerifierLimits limits,
  bool Function(String feature) collect,
) {
  if (data.length != b.size) {
    throw PluxException(
      PluxErrorCode.bundleMalformed,
      'bundle $ref is ${data.length} bytes, not the ${b.size} the manifest '
      'names',
    );
  }
  final container = verifyBundle(
    data,
    b.hash,
    limits: limits,
    supportsFeature: collect,
  );
  return (
    RecordBundle(
      key: key,
      version: version,
      hash: hexEncode(b.hash),
      features:
          fbs.Meta(container.ofKind(SectionKind.meta).single.data)
              .requiredFeatures ??
          const [],
    ),
    container,
  );
}

/// The record of the overlay release of [manifest], numbered [sequence].
ReleaseRecord _recordOf(
  VerifiedManifest manifest,
  int sequence,
  List<RecordBundle> bundles,
  (List<String>, List<String>) assets,
  Uint8List signed,
  List<DocumentSignature> signatures,
) => ReleaseRecord(
  sequence: sequence,
  source: ReleaseSource.sync,
  bundles: bundles,
  assets: assets.$1,
  onDemand: assets.$2,
  signed: signed,
  signatures: [
    for (final s in signatures)
      {'keyid': s.keyId, 'alg': s.algorithm, 'sig': base64.encode(s.signature)},
  ],
  killSwitches: manifest.control.killSwitches,
  appKillSwitch: manifest.control.appKillSwitch,
  message: manifest.control.message,
);

/// Verifies the dev bundle in the order of ADR-0029, then writes the
/// overlay's objects. The overlay is touched only after everything has
/// verified.
Future<_Staged> _verifyAndWrite(_Job job) async {
  final features = <String>{};
  bool collect(String f) {
    features.add(f);
    return true;
  }

  final (signed, signatures) = _envelope(job.manifest);
  final manifest = await verifyManifest(
    signed,
    signatures,
    VerificationContext(
      keys: job.keys,
      app: job.app,
      environment: job.environment,
      channel: job.channel,
      now: job.now,
      highestAccepted: job.highest + 1,
      runtimeVersion: job.runtimeVersion,
      supportsFeature: collect,
      development: true,
    ),
  );
  if (manifest.releaseSequence != job.sequence) {
    throw _invalid(
      'the manifest is for sequence ${manifest.releaseSequence}, '
      'the frame for ${job.sequence}',
    );
  }
  final named = _named(manifest);
  for (final ref in job.sections.keys) {
    if (!named.containsKey(ref)) {
      throw const PluxException(
        PluxErrorCode.bundleMalformed,
        'the frame carries a bundle the manifest does not name',
      );
    }
  }

  final source = ReleaseStore.open(job.sourceRoot);
  final sourceActive = source.pointer.active;
  final sourceRecord = sourceActive == null
      ? null
      : source.record(sourceActive);
  final held = {
    for (final b in sourceRecord?.bundles ?? const <RecordBundle>[])
      'sha256:${b.hash}': b,
  };

  final bundles = <RecordBundle>[];
  final contents = <String, Uint8List>{};
  final pageHashes = <String, String>{};
  for (final MapEntry(key: ref, value: (key, version, b)) in named.entries) {
    final supplied = job.sections[ref];
    final Uint8List data;
    if (supplied != null) {
      data = supplied;
    } else if (held.containsKey(ref)) {
      data = File(source.objectPath(ObjectKind.bundles, held[ref]!.hash))
          .readAsBytesSync();
    } else {
      throw PluxException(
        PluxErrorCode.bundleMalformed,
        'bundle $ref is neither in the frame nor in the previous release',
      );
    }
    final (entry, container) = _checked(
      data,
      ref,
      key,
      version,
      b,
      job.limits,
      collect,
    );
    contents[entry.hash] = data;
    bundles.add(entry);
    for (final s in container.ofKind(SectionKind.page)) {
      pageHashes[_pageId(s)] = hexEncode(s.hash);
    }
  }

  final before = <String, String>{};
  for (final b in sourceRecord?.bundles ?? const <RecordBundle>[]) {
    final file = File(source.objectPath(ObjectKind.bundles, b.hash));
    if (!file.existsSync()) continue;
    final c = BundleContainer.parse(file.readAsBytesSync());
    for (final s in c.ofKind(SectionKind.page)) {
      before[_pageId(s)] = hexEncode(s.hash);
    }
  }
  final pages = [
    for (final MapEntry(key: id, value: hash) in pageHashes.entries)
      if (before[id] != hash) id,
  ]..sort();

  // Everything verified: only now is the overlay touched. A host that keeps
  // its dev bundles leaves the kept set and the release it names in place:
  // the new set replaces them once it is sealed (ADR-0118).
  if (job.fresh && !job.keeps && Directory(job.overlayRoot).existsSync()) {
    Directory(job.overlayRoot).deleteSync(recursive: true);
  }
  final overlay = ReleaseStore.open(job.overlayRoot);
  for (final MapEntry(key: hash, value: data) in contents.entries) {
    if (!overlay.hasObject(ObjectKind.bundles, hash)) {
      overlay.writeObject(ObjectKind.bundles, hash, data);
    }
  }
  final appHash = [
    for (final (key, _, b) in named.values)
      if (key == '') hexEncode(b.hash),
  ].single;
  final assets = await _obtainAssets(job, overlay, contents, appHash);
  return _Staged(
    _recordOf(manifest, job.sequence, bundles, assets, signed, signatures),
    features,
    pages,
  );
}

/// What opening a kept set needs on the background isolate; every field
/// can be sent.
final class _OpenJob {
  const _OpenJob({
    required this.overlayRoot,
    required this.key,
    required this.keys,
    required this.app,
    required this.environment,
    required this.channel,
    required this.name,
    required this.runtimeVersion,
    required this.limits,
    required this.device,
  });

  final String overlayRoot;
  final Uint8List? key;
  final List<TrustedKey> keys;
  final String app;
  final String environment;
  final String channel;
  final String name;
  final String runtimeVersion;
  final VerifierLimits limits;
  final AssetDevice device;
}

/// A kept set, opened and verified.
final class _Opened {
  const _Opened(this.record, this.plain, this.features, this.about);

  final ReleaseRecord record;

  /// The plain bundles, by plugin key (empty for the app bundle).
  final Map<String, Uint8List> plain;
  final Set<String> features;
  final PluxKeptDevApp about;
}

/// Opens the kept set of [job] and verifies it as a dev bundle is verified
/// (ADR-0029, `SEC-052`) before anything beyond a container header is
/// parsed: the manifest's signature under the trusted keys, a development
/// manifest for this app, environment and channel, the sequence the set
/// names, and each bundle's size and hash. The manifest's expiry is checked
/// as of when the phone received it (ADR-0118, "Expiry"). Null when nothing
/// is kept.
Future<_Opened?> _openAndVerify(_OpenJob job) async {
  final kept = readDevKept(
    job.overlayRoot,
    key: job.key,
    app: job.app,
    environment: job.environment,
    channel: job.channel,
  );
  if (kept == null) return null;
  final features = <String>{};
  bool collect(String f) {
    features.add(f);
    return true;
  }

  final (signed, signatures) = _envelope(kept.envelope);
  final manifest = await verifyManifest(
    signed,
    signatures,
    VerificationContext(
      keys: job.keys,
      app: job.app,
      environment: job.environment,
      channel: job.channel,
      now: kept.receivedAt,
      highestAccepted: kept.sequence,
      runtimeVersion: job.runtimeVersion,
      supportsFeature: collect,
      development: true,
    ),
  );
  if (manifest.releaseSequence != kept.sequence) {
    throw _invalid(
      'the kept manifest is for sequence ${manifest.releaseSequence}, '
      'the set for ${kept.sequence}',
    );
  }
  final bundles = <RecordBundle>[];
  final plain = <String, Uint8List>{};
  final files = <String>{};
  final onDemand = <String>{};
  final store = ReleaseStore.open(job.overlayRoot);
  for (final MapEntry(key: ref, value: (key, version, b)) in _named(
    manifest,
  ).entries) {
    final data = kept.bundles[hexEncode(b.hash)];
    if (data == null) {
      throw PluxException(
        PluxErrorCode.bundleMalformed,
        'bundle $ref is not in the kept set',
      );
    }
    final (entry, container) = _checked(
      data,
      ref,
      key,
      version,
      b,
      job.limits,
      collect,
    );
    bundles.add(entry);
    plain[key] = data;
    // The asset files the set uses and the overlay's store holds; they were
    // checked against their hash when they were stored (ADR-0117).
    for (final a in assetsOf(container)) {
      // Fetched when a widget shows it (AST-005); kept while the set is.
      if (a.onDemand) {
        onDemand.addAll(onDemandFiles(a, job.device));
        continue;
      }
      final preferred = preferredFiles(a, job.device);
      for (final h in [
        if (preferred.isNotEmpty) preferred.first,
        for (final f in a.localeFiles ?? const <fbs.AssetLocaleFile>[])
          hexEncode(f.hash ?? const []),
      ]) {
        if (h.isNotEmpty && store.hasObject(ObjectKind.assets, h)) {
          files.add(h);
        }
      }
    }
  }
  // Its name and time only; nothing else in it is trusted.
  final about = readDevKeptAbout(job.overlayRoot);
  return _Opened(
    _recordOf(
      manifest,
      kept.sequence,
      bundles,
      (files.toList()..sort(), onDemand.toList()..sort()),
      signed,
      signatures,
    ),
    plain,
    features,
    PluxKeptDevApp(
      appId: job.app,
      environment: job.environment,
      channel: job.channel,
      name: about?.name ?? job.name,
      sequence: kept.sequence,
      updatedAt: about?.updatedAt ?? kept.receivedAt,
    ),
  );
}

/// Obtains the asset files the verified [bundles] index (ADR-0117), as a
/// release's sync does: per asset the file this device prefers, and every
/// per-locale file (I18N-012). A file the overlay holds is kept; one the
/// production store holds is copied once its size and SHA-256 are checked
/// again; the rest are downloaded from the server's content-addressed
/// object route and committed only when their size and SHA-256 match what
/// the signed bundle lists (SEC-052). A file that does not arrive or does
/// not match, or a total over the quota, refuses the frame. Returns the
/// files the overlay release uses, sorted.
Future<(List<String>, List<String>)> _obtainAssets(
  _Job job,
  ReleaseStore overlay,
  Map<String, Uint8List> bundles,
  String appHash,
) async {
  final sizes = <String, int>{};
  final onDemand = <String>{};
  for (final data in bundles.values) {
    for (final a in assetsOf(BundleContainer.parse(data))) {
      // Fetched when a widget shows it (AST-005, ADR-0122).
      if (a.onDemand) {
        onDemand.addAll(onDemandFiles(a, job.fetch.device));
        continue;
      }
      final files = preferredFiles(a, job.fetch.device);
      if (files.isNotEmpty) sizes[files.first] = fileSize(a, files.first);
      for (final f in a.localeFiles ?? const <fbs.AssetLocaleFile>[]) {
        final h = hexEncode(f.hash ?? const []);
        if (h.isNotEmpty) sizes[h] = f.size;
      }
    }
  }
  final production = ReleaseStore.open(job.productionRoot);
  final missing = <String>[];
  for (final MapEntry(key: h, value: size) in sizes.entries) {
    if (overlay.hasObject(ObjectKind.assets, h)) continue;
    if (production.hasObject(ObjectKind.assets, h)) {
      final data = File(production.objectPath(ObjectKind.assets, h))
          .readAsBytesSync();
      if (data.length == size && sha256.convert(data).toString() == h) {
        overlay.writeObject(ObjectKind.assets, h, data);
        continue;
      }
    }
    missing.add(h);
  }
  missing.sort();
  final needed = missing.fold<int>(0, (n, h) => n + sizes[h]!);
  final frame = bundles.values.fold<int>(0, (n, b) => n + b.length);
  final quota = _quotaOf(bundles[appHash]!, job.fetch.diskQuota);
  // A host that keeps its dev bundles holds the kept set too (ADR-0118).
  final kept = job.keeps ? devKeptBytes(job.overlayRoot) : 0;
  final total = overlay.keptUsage() + frame + needed + kept;
  if (total > quota) {
    throw PluxException(
      PluxErrorCode.diskQuotaExceeded,
      'the dev bundle and its assets need $total bytes, over the quota of '
      '$quota',
    );
  }
  if (missing.isNotEmpty) await _download(job.fetch, overlay, missing, sizes);
  return (sizes.keys.toList()..sort(), onDemand.toList()..sort());
}

/// The quota in effect: the app bundle's `device.diskQuota` (its default
/// when the bundle sets none) within the host's [cap] (SYN-012, LIM-004).
int _quotaOf(Uint8List app, int cap) {
  var quota = PluxLimit.deviceDiskQuota.defaultValue;
  final meta = fbs.Meta(
    BundleContainer.parse(app).ofKind(SectionKind.meta).single.data,
  );
  for (final l in meta.limits ?? const <fbs.Limit>[]) {
    if (l.key == PluxLimit.deviceDiskQuota.key) quota = l.value;
  }
  return quota < cap ? quota : cap;
}

/// Downloads [missing] from the object route into [overlay] as the paired
/// device, each checked against the size and SHA-256 its bundle lists before
/// it is committed.
Future<void> _download(
  _AssetFetch fetch,
  ReleaseStore overlay,
  List<String> missing,
  Map<String, int> sizes,
) async {
  final token = fetch.rootIsolateToken;
  if (token != null) BackgroundIsolateBinaryMessenger.ensureInitialized(token);
  final client = fetch.httpClient();
  final access = DevObjectClient(fetch.access);
  final downloader = Downloader(
    client,
    parallelism: fetch.parallelism,
    sleep: access.sleep,
  );
  final queue = [...missing];
  Future<void> worker() async {
    while (queue.isNotEmpty) {
      final h = queue.removeAt(0);
      final part = overlay.partPath('asset-$h');
      try {
        await downloader.fetch(
          Download.asDevice(
            (kind: ObjectKind.assets, hash: h),
            part,
            expectedSize: sizes[h],
          ),
          device: access,
        );
      } on DownloadFailed catch (e) {
        throw PluxException(
          PluxErrorCode.syncFailed,
          'asset file $h of the dev bundle did not arrive: ${e.cause}',
        );
      } on ApiError catch (e) {
        throw PluxException(
          PluxErrorCode.syncFailed,
          'asset file $h of the dev bundle did not arrive: $e',
        );
      }
      final file = File(part);
      final got = (await sha256.bind(file.openRead()).first).toString();
      if (file.lengthSync() != sizes[h] || got != h) {
        file.deleteSync();
        throw PluxException(
          PluxErrorCode.assetHashMismatch,
          'asset file $h of the dev bundle arrived as $got',
        );
      }
      overlay.commitObject(ObjectKind.assets, h, part);
    }
  }

  try {
    await Future.wait([
      for (var i = 0; i < fetch.parallelism && i < missing.length; i++)
        worker(),
    ]);
  } finally {
    client.close();
  }
}

String _pageId(Section s) {
  final b = ByteData.sublistView(s.id);
  return uuidString((b.getUint64(0), b.getUint64(8)));
}

/// The signed bytes and the signatures of the manifest envelope. Nothing
/// but the envelope is read before the signature has been checked.
(Uint8List, List<DocumentSignature>) _envelope(Uint8List manifest) {
  if (manifest.isEmpty || manifest.length > _maxEnvelopeBytes) {
    throw _invalid('the dev manifest is empty or too large');
  }
  try {
    final json = jsonDecode(utf8.decode(manifest)) as Map<String, Object?>;
    final signed = base64.decode(json['signed']! as String);
    final signatures = [
      for (final s
          in (json['signatures']! as List<Object?>)
              .cast<Map<String, Object?>>())
        DocumentSignature.fromJson(s),
    ];
    if (!isCanonicalJson(signed)) {
      throw _invalid('the signed manifest is not in canonical form');
    }
    return (signed, signatures);
  } on FormatException {
    throw _invalid('the dev manifest is not a signed envelope');
  } on TypeError {
    throw _invalid('the dev manifest is not a signed envelope');
  }
}
