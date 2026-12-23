// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// The update metadata part of a sync (SEC-050, SEC-051, SEC-056, SEC-041,
/// B11): the device follows the root chain from the root it embeds, then
/// verifies `timestamp`, `snapshot` and the manifest against it, before the
/// manifest is accepted. The timestamp is checked on every sync, also when
/// the manifest has not changed, so that a server that stops answering with
/// fresh metadata is noticed. A failure means the new release is not
/// activated; the release that runs is untouched, and an expired document
/// never stops it.
///
/// The certificate pins a verified root carries replace the Plux host's
/// pins (SEC-041).
///
/// It runs on the sync isolate (L-6); the engine calls it between receiving
/// the manifest and verifying it (SEC-052).
///
/// A control check runs beside a sync, and both keep what they accept in one
/// state. Each change is therefore one step without a wait in it, made on
/// the state as it is then: a version, a root or a pin the other has
/// accepted meanwhile is never put back.
library;

import 'dart:typed_data';

import 'package:plux_flutter/src/errors/plux_exception.dart';
import 'package:plux_flutter/src/security/pins.dart';
import 'package:plux_flutter/src/store/metadata_state.dart';
import 'package:plux_flutter/src/sync/api_client.dart';
import 'package:plux_flutter/src/verify/manifest.dart';
import 'package:plux_flutter/src/verify/update_metadata.dart';

/// What a verified chain yields.
final class MetadataTrust {
  const MetadataTrust._(this.targetsKeys, this._floor, this._rootVersion);

  /// The keys the verified root lists for the targets role, in the form the
  /// manifest verifier takes: after a rotation they replace the embedded
  /// ones.
  final List<TrustedKey> targetsKeys;

  final MetadataFloor _floor;
  final int _rootVersion;
}

/// Verifies the update metadata of a sync against the state kept on the
/// device.
final class MetadataSync {
  /// Creates the verifier for one app and environment. The trust anchor is
  /// the root document the app embeds ([embeddedRoot], `root.json`), or
  /// else the root made from its [keys] (SEC-051). [production] refuses
  /// development keys (SEC-056). The pins of a verified root for [host]
  /// replace those of [pins].
  MetadataSync({
    required this.api,
    required this.store,
    required this.keys,
    required this.appId,
    required this.environment,
    required this.production,
    this.embeddedRoot,
    this.host = '',
    this.pins,
    DateTime Function()? clock,
  }) : _clock = clock ?? DateTime.now;

  /// The API client.
  final PluxApiClient api;

  /// Where the accepted state is kept.
  final MetadataStore store;

  /// The keys the app embeds (`keys.json`).
  final List<TrustedKey> keys;

  /// The root file the app embeds, or null.
  final Uint8List? embeddedRoot;

  /// The app.
  final String appId;

  /// The environment key.
  final String environment;

  /// Whether this is a production runtime (SEC-056).
  final bool production;

  /// The Plux server's host name, whose pins a root may carry.
  final String host;

  /// The pins in force for the Plux host, replaced from verified roots.
  final PinSet? pins;

  final DateTime Function() _clock;

  /// Applies the pins a previous sync stored to [set], at launch, so that
  /// the first connection already uses them (SEC-041).
  static void applyStoredPins(PinSet set, MetadataState state) {
    if (state.pins.length >= minPins && state.pinsVersion > set.version) {
      set.replace(state.pins, version: state.pinsVersion);
    }
  }

  /// Verifies the metadata of a manifest response, or returns null when the
  /// environment has none (the manifest alone is verified, as before). Throws
  /// a [PluxException] when the chain does not hold; the caller then keeps
  /// the release that runs and activates nothing new.
  Future<MetadataTrust?> verify(DeviceToken token, ManifestResponse res) async {
    var state = store.read();
    final ref = res.metadata;
    if (ref == null) {
      if (state.floor.timestamp > 0) {
        // An environment that had metadata does not lose it (SEC-050).
        throw const PluxException(
          PluxErrorCode.updateMetadataInvalid,
          'the manifest carries no update metadata, which this environment '
          'had before',
          details: {'fault': MetadataFault.rollback},
        );
      }
      return null;
    }
    if (ref.environmentId.isNotEmpty &&
        ref.environmentId != state.environmentId) {
      state = store.update(
        (latest) => latest.copyWith(environmentId: ref.environmentId),
      );
    }
    if (state.environmentId.isEmpty) {
      throw const PluxException(
        PluxErrorCode.updateMetadataInvalid,
        'the manifest names no environment for its update metadata',
        details: {'fault': MetadataFault.format},
      );
    }
    final environmentId = state.environmentId;
    return _underRoot(token, state, ref.rootVersion, (trusted, now) async {
      final floor = await _chain(environmentId, trusted, now, (
        timestamp,
        snapshot,
        verifier,
      ) async {
        final targets = await verifier.targets(res.signed!, [
          for (final s in res.signatures) _signature(s),
        ], snapshot);
        return MetadataFloor(
          timestamp: timestamp.version,
          snapshot: snapshot.version,
          targets: targets.version,
        );
      });
      return MetadataTrust._(
        targetsKeysOf(trusted.root),
        floor,
        trusted.root.version,
      );
    });
  }

  /// Checks the newest timestamp when the manifest has not changed: it must
  /// verify under the root, be unexpired and not older than the one seen
  /// before. Nothing is checked for an environment that has no metadata.
  Future<void> checkTimestamp(DeviceToken token) async {
    final state = store.read();
    if (state.floor.timestamp == 0 || state.environmentId.isEmpty) return;
    final version = await _underRoot(token, state, 0, (trusted, now) async {
      final verifier = MetadataVerifier(
        root: trusted.root,
        now: now,
        production: production,
        keyEnvironments: trusted.state.keyEnvironments,
        floor: trusted.state.floor,
      );
      final bytes = await api.metadataFile(
        state.environmentId,
        'timestamp.json',
        maxBytes: metadataMaxBytes,
      );
      return (await verifier.timestamp(bytes)).version;
    });
    store.update(
      (latest) => latest.copyWith(
        floor: latest.floor.raisedTo(MetadataFloor(timestamp: version)),
      ),
    );
  }

  /// Verifies a control document file of [channel] under the trusted root
  /// (SYN-060, SEC-052), following the root chain first when the keys are
  /// not known or have rotated. Throws `PLX-3100`, `PLX-3101` or
  /// `PLX-3102`; nothing of the document is read before the signature
  /// holds. A version is trusted only once [commitControl] records it.
  Future<ControlEnvelope> verifyControl(
    DeviceToken token,
    Uint8List raw,
    String channel,
  ) => _underRoot(token, store.read(), 0, (trusted, now) {
    checkRootUnexpired(trusted.root, now);
    return MetadataVerifier(
      root: trusted.root,
      now: now,
      production: production,
      keyEnvironments: trusted.state.keyEnvironments,
      floor: trusted.state.floor,
    ).control(raw, ControlScope(appId, environment, channel));
  });

  /// Records that control document [version] has been verified and read,
  /// so that nothing older is accepted later (`PLX-3102`).
  void commitControl(int version) {
    store.update(
      (latest) => latest.copyWith(
        floor: latest.floor.raisedTo(MetadataFloor(control: version)),
      ),
    );
  }

  /// Whether the root [trust] was verified under is still the newest one the
  /// device knows. A control check may have followed the root chain since,
  /// and a newer root may no longer vouch for the keys (SEC-051).
  bool holds(MetadataTrust trust) =>
      _versionOf(store.read().root) <= trust._rootVersion;

  /// The version of a root file kept after it was verified; 0 for none.
  static int _versionOf(Uint8List? root) =>
      root == null ? 0 : parseRoot(parseMetadataDocument(root)).version;

  /// Records the versions of a chain whose manifest has been accepted, so
  /// that nothing older is accepted later (SEC-050). The state is read
  /// again: a control document may have raised its own floor meanwhile.
  void commit(MetadataTrust trust) {
    store.update(
      (latest) => latest.copyWith(floor: latest.floor.raisedTo(trust._floor)),
    );
  }

  /// Runs [action] under the trusted root, first following the root chain
  /// when the manifest names a newer root, when the key environments are
  /// not yet known or the root has expired, and once more when the action
  /// fails the signature threshold, since the keys may have rotated.
  Future<T> _underRoot<T>(
    DeviceToken token,
    MetadataState state,
    int rootHint,
    Future<T> Function(_Trusted trusted, DateTime now) action,
  ) async {
    final now = _clock();
    var current = await _start(state);
    var refreshed = false;
    Future<void> refresh() async {
      current = await _refreshRoots(token, current, now);
      refreshed = true;
    }

    final expires = current.root.expires;
    if (rootHint > current.root.version ||
        current.state.keyEnvironments.isEmpty ||
        (expires != null && !now.isBefore(expires))) {
      await refresh();
    }
    current = _withPins(current);
    try {
      return await action(current, now);
    } on PluxException catch (e) {
      if (refreshed || metadataFault(e) != MetadataFault.threshold) rethrow;
      await refresh();
      current = _withPins(current);
      return action(current, now);
    }
  }

  /// The root to start from: the one stored, unless the app embeds a newer
  /// one, then the embedded one.
  Future<_Trusted> _start(MetadataState state) async {
    final embedded = embeddedRoot == null
        ? rootFromKeys(keys)
        : await loadRoot(embeddedRoot!);
    final stored = state.root == null ? null : await loadRoot(state.root!);
    final root = stored != null && stored.version >= embedded.version
        ? stored
        : embedded;
    return _Trusted(root, state);
  }

  /// Follows the root chain since the trusted root (SEC-051) and learns the
  /// keys' environments (SEC-056); keeps what it accepted.
  Future<_Trusted> _refreshRoots(
    DeviceToken token,
    _Trusted from,
    DateTime now,
  ) async {
    final answer = await api.rootKeys(
      token: token,
      appId: appId,
      environment: environment,
      sinceRootVersion: from.root.version,
    );
    if (production &&
        answer.keys.any((k) => k.environmentType != environmentProduction)) {
      throw const PluxException(
        PluxErrorCode.developmentKeyInProduction,
        'the server lists a key that is not a production key',
        details: {'fault': MetadataFault.developmentKey},
      );
    }
    final root = await rootChain(from.root, answer.roots, now);
    var followedFurther = false;
    final next = store.update((latest) {
      if (_versionOf(latest.root) > root.version) {
        // The chain was followed further while this answer was on its way.
        followedFurther = true;
        return latest;
      }
      return latest.copyWith(
        root: answer.roots.isEmpty ? null : answer.roots.last,
        keyEnvironments: {
          for (final k in answer.keys) k.keyId: k.environmentType,
        },
      );
    });
    return _Trusted(followedFurther ? await loadRoot(next.root!) : root, next);
  }

  /// Puts the pins of the root in use into force when it carries pins for
  /// the Plux host and is newer than the root they came from (SEC-041). A
  /// root without pins leaves the pins as they are; there are never fewer
  /// than [minPins].
  _Trusted _withPins(_Trusted t) {
    final list = t.root.pins[host];
    if (list == null) return t;
    if (t.root.version <= store.read().pinsVersion) return t;
    final set = pins;
    if (set != null && t.root.version > set.version) {
      set.replace(list, version: t.root.version);
    }
    final next = store.update(
      (latest) => t.root.version <= latest.pinsVersion
          ? latest
          : latest.copyWith(pins: list, pinsVersion: t.root.version),
    );
    return _Trusted(t.root, next);
  }

  /// Fetches and verifies the timestamp and the snapshot it names, then
  /// calls [last] with them to verify what the snapshot pins.
  Future<MetadataFloor> _chain(
    String environmentId,
    _Trusted trusted,
    DateTime now,
    Future<MetadataFloor> Function(
      TimestampMetadata timestamp,
      SnapshotMetadata snapshot,
      MetadataVerifier verifier,
    )
    last,
  ) async {
    checkRootUnexpired(trusted.root, now);
    final verifier = MetadataVerifier(
      root: trusted.root,
      now: now,
      production: production,
      keyEnvironments: trusted.state.keyEnvironments,
      floor: trusted.state.floor,
    );
    Future<Uint8List> fetch(String file) =>
        api.metadataFile(environmentId, file, maxBytes: metadataMaxBytes);
    final timestamp = await verifier.timestamp(await fetch('timestamp.json'));
    final snapshot = await verifier.snapshot(
      await fetch('${timestamp.snapshotVersion}.snapshot.json'),
      timestamp,
    );
    return last(timestamp, snapshot, verifier);
  }

  DocumentSignature _signature(Map<String, Object?> json) {
    try {
      return DocumentSignature.fromJson(json);
    } on Object {
      throw const PluxException(
        PluxErrorCode.updateMetadataInvalid,
        'a manifest signature is malformed',
        details: {'fault': MetadataFault.format},
      );
    }
  }
}

/// The Ed25519 keys [root] lists for the targets role, in the form the
/// manifest verifier takes: after a rotation they replace the embedded
/// ones.
List<TrustedKey> targetsKeysOf(RootMetadata root) => [
  for (final id in root.role('targets').keyIds)
    if (canonicalAlgorithm(root.keys[id]!.algorithm) == algEd25519)
      TrustedKey(
        keyId: id,
        algorithm: ed25519Algorithm,
        role: 'targets',
        publicKey: root.keys[id]!.publicKey,
      ),
];

/// The `targets` keys a verified root chain lists (SEC-051): the root made
/// from the [pinned] keys is the trust anchor, [chain] the signed root files
/// after it, each verified against its predecessor, and the last must not
/// have expired at [now]. This is the walk of a sync, run once with no
/// store. A chain the pinned keys do not vouch for throws a [PluxException]
/// (`PLX-3100` and its neighbours); nothing is returned for it.
Future<List<TrustedKey>> verifiedTargetsKeys({
  required List<TrustedKey> pinned,
  required List<Uint8List> chain,
  required DateTime now,
}) async => targetsKeysOf(await rootChain(rootFromKeys(pinned), chain, now));

final class _Trusted {
  const _Trusted(this.root, this.state);
  final RootMetadata root;
  final MetadataState state;
}
