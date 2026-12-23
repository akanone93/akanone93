// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// The device side of the signed control document (SYN-060, REL-060,
/// ADR-0077): fetch it with `If-None-Match` and DPoP like the manifest,
/// verify it before reading a byte of it (SEC-052), keep it, and carry out
/// the forced rollback it orders. It runs on the sync isolate (L-6); the UI
/// isolate gets a [ControlOutcome] to apply.
///
/// The kill switches of the newest verified document stay in force when no
/// fresh document can be fetched, also past its expiry: the device fails
/// closed for switches only, and the app keeps working.
library;

import 'dart:io';

import 'package:plux_flutter/src/control/control_reader.dart';
import 'package:plux_flutter/src/control/control_snapshot.dart';
import 'package:plux_flutter/src/errors/plux_exception.dart';
import 'package:plux_flutter/src/store/control_store.dart';
import 'package:plux_flutter/src/store/release_store.dart';
import 'package:plux_flutter/src/sync/api_client.dart';
import 'package:plux_flutter/src/sync/metadata_sync.dart';
import 'package:plux_flutter/src/verify/bundle_verifier.dart';

/// What one check of the control document found.
final class ControlOutcome {
  /// Creates an outcome.
  const ControlOutcome({
    this.snapshot,
    this.fresh = false,
    this.expired = false,
    this.error,
    this.rolledBackTo,
  });

  /// The newest verified document, or null when the device never had one.
  final ControlSnapshot? snapshot;

  /// Whether this check accepted a document newer than the one held.
  final bool fresh;

  /// Whether [snapshot] is past its expiry. Its switches stay in force; its
  /// mandatory update and rollback are not acted on.
  final bool expired;

  /// Why the check could not use a document, or why the rollback failed:
  /// `PLX-3100`, `PLX-3101`, `PLX-3102` or `PLX-3003`. An unreachable
  /// server is not an error here, it is the offline case.
  final PluxException? error;

  /// The sequence of the release the forced rollback activated, or null
  /// when this check rolled nothing back.
  final int? rolledBackTo;
}

/// Fetches, verifies and keeps the control document.
final class ControlSync {
  /// Creates the check for [channel].
  ControlSync({
    required this.api,
    required this.metadata,
    required this.releases,
    required this.documents,
    required this.limits,
    required this.channel,
    required this.token,
    required DateTime Function() clock,
  }) : _clock = clock; // ignore: prefer_initializing_formals

  /// The API client.
  final PluxApiClient api;

  /// Verifies the document under the trusted root.
  final MetadataSync metadata;

  /// The release store, for a forced rollback.
  final ReleaseStore releases;

  /// Where the document is kept.
  final ControlDocumentStore documents;

  /// The FlatBuffers verifier's limits.
  final VerifierLimits limits;

  /// The channel the device follows.
  final String channel;

  /// The device token, registering the device when it has none.
  final Future<DeviceToken> Function() token;

  final DateTime Function() _clock;

  Future<void> _last = Future.value();

  /// The forced rollback in force: the one the newest verified document
  /// carries, read from the store, where a check in another isolate may have
  /// put it. Past the document's expiry it still holds withdrawn releases
  /// back, as the switches stay in force.
  ///
  /// A stored document that cannot be read may have carried an order, so
  /// until a check has replaced it every later release is held back.
  ForcedRollback? get order {
    final stored = documents.read();
    if (stored != null) return stored.snapshot.rollback;
    final active = releases.pointer.active;
    return active == null || !documents.exists
        ? null
        : ForcedRollback(releaseId: '', releaseSequence: active);
  }

  /// Whether the order in force keeps the release [sequence] off this
  /// device. A device with nothing good to stay on takes what the channel
  /// offers: one with no release to run, and one that runs a withdrawn
  /// release and does not hold the one to go back to.
  bool holdsBack(int sequence) {
    final active = releases.pointer.active;
    final order = this.order;
    return active != null &&
        order != null &&
        order.withdraws(sequence) &&
        (!order.withdraws(active) || releases.retains(order.releaseSequence));
  }

  /// Checks the server once. Never throws: a failure is in the outcome,
  /// and the document held stays in force. It runs beside a sync, but after
  /// the check before it: an answer that took long would otherwise meet the
  /// newer document of a later check.
  Future<ControlOutcome> check() {
    final next = _last.then((_) => _check());
    _last = next.then((_) {}, onError: (_) {});
    return next;
  }

  Future<ControlOutcome> _check() async {
    final held = documents.read();
    var current = held;
    PluxException? error;
    try {
      final device = await token();
      final res = await api.signedControl(
        token: device,
        channel: channel,
        ifNoneMatch: held?.etag ?? '',
      );
      if (!res.notModified) {
        final next = await _verified(device, res);
        // In force even when it cannot be kept: a full disk must not leave a
        // switched-off part running. The next check fetches it again.
        current = next;
        _keep(next);
      }
    } on PluxException catch (e) {
      error = e;
    } on FileSystemException catch (e) {
      error = _notStored(e);
    } on ApiError {
      // Offline or refused by the network: the document held stays.
    }
    return _outcome(current, held, error);
  }

  /// Verifies and reads the file of [res].
  Future<StoredControl> _verified(
    DeviceToken device,
    ControlResponse res,
  ) async {
    final envelope = await metadata.verifyControl(device, res.signed!, channel);
    final snapshot = readControlDocument(envelope, limits);
    return StoredControl(etag: res.etag, snapshot: snapshot);
  }

  void _keep(StoredControl next) {
    metadata.commitControl(next.snapshot.version);
    documents.write(next);
  }

  PluxException _notStored(FileSystemException e) => PluxException(
    PluxErrorCode.syncFailed,
    'the control document could not be kept or followed: ${e.message}',
  );

  ControlOutcome _outcome(
    StoredControl? current,
    StoredControl? held,
    PluxException? error,
  ) {
    if (current == null) return ControlOutcome(error: error);
    final snapshot = current.snapshot;
    final expired = !_clock().isBefore(snapshot.expiresAt);
    final fresh = held == null || held.snapshot.version != snapshot.version;
    final order = snapshot.rollback;
    var failure = error;
    int? rolledBackTo;
    if (order != null && !expired) {
      try {
        if (_follow(order)) {
          rolledBackTo = order.releaseSequence;
        } else if (_stranded(order)) {
          failure ??= _notRetained(order);
        }
      } on PluxException catch (e) {
        failure ??= e;
      } on FileSystemException catch (e) {
        failure ??= _notStored(e);
      }
    }
    return ControlOutcome(
      snapshot: snapshot,
      fresh: fresh,
      expired: expired,
      error: failure,
      rolledBackTo: rolledBackTo,
    );
  }

  /// Takes the releases [order] withdraws off the device: goes back from a
  /// withdrawn active release to the one it names, with nothing staged, and
  /// otherwise drops a withdrawn staged one. Returns whether the device went
  /// back.
  ///
  /// It looks only at what the device runs now, so it needs no record of
  /// orders followed: a document the server renews takes nothing away from a
  /// device that has moved on to a newer release, and whatever put a
  /// withdrawn release back is undone at the next check.
  bool _follow(ForcedRollback order) => releases.exclusively(() {
    final p = releases.pointer;
    final active = p.active;
    if (active == null) return false;
    if (order.withdraws(active)) {
      return releases.rollbackTo(order.releaseSequence);
    }
    if (p.staged case final int staged when order.withdraws(staged)) {
      releases.unstage();
    }
    return false;
  });

  /// Whether the device runs a release [order] withdraws and could not go
  /// back, since it does not hold the release the order names.
  bool _stranded(ForcedRollback order) {
    final active = releases.pointer.active;
    return active == null || order.withdraws(active);
  }

  PluxException _notRetained(ForcedRollback order) => PluxException(
    PluxErrorCode.rollbackRejected,
    'the forced rollback names release ${order.releaseId}, which the device '
    'does not retain',
    details: {'sequence': '${order.releaseSequence}'},
  );
}
