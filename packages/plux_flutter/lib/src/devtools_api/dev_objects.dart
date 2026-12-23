// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// The downloads of a dev session's files on a background isolate, with the
/// credentials of the isolate that paired the device (`DEV-010`, `DEP-041`,
/// `SEC-021`, ADR-0117 "Who may download").
///
/// The files of a draft are served to a device paired with the session
/// only, so every request carries a token and a DPoP proof. The background
/// isolate, which downloads, hashes and writes (layering rule L-6), holds
/// neither the token nor the key: for each request it names the object over
/// a port, and gets the address and the two headers of that one request.
/// [DevObjectServer] answers; [DevObjectClient] asks.
library;

import 'dart:async';
import 'dart:isolate';

import 'package:plux_flutter/src/errors/plux_exception.dart';
import 'package:plux_flutter/src/sync/api_client.dart' show ApiError;
import 'package:plux_flutter/src/sync/downloader.dart';
import 'package:plux_flutter/src/sync/object_access.dart';

/// What the background isolate sends.
sealed class _Message {
  const _Message();
}

/// Asks for the next request of [object]; replies an [ObjectRequest], or the
/// [ApiError] or [PluxException] that kept the device from making one.
final class _Request extends _Message {
  const _Request(this.object, this.reply);
  final StoredObject object;
  final SendPort reply;
}

/// How the server answered [request]; no reply.
final class _Answered extends _Message {
  const _Answered(this.request, this.nonce, this.refused);
  final ObjectRequest request;
  final String? nonce;
  final bool refused;
}

/// Waits for [duration]; replies whether the downloads go on.
final class _Wait extends _Message {
  const _Wait(this.duration, this.reply);
  final Duration duration;
  final SendPort reply;
}

/// Serves an [ObjectAccess] to one background isolate until [close].
final class DevObjectServer {
  /// Creates the server over the device's [access]. The isolate waits here,
  /// on [waits], so cancelling them ends the waits of its downloads.
  DevObjectServer(this.access, this.waits) {
    _port.listen((m) => unawaited(_handle(m as _Message)));
  }

  /// The device's access.
  final ObjectAccess access;

  /// The waits of the isolate's downloads.
  final DownloadWaits waits;

  final ReceivePort _port = ReceivePort();

  /// Where a [DevObjectClient] sends its messages.
  SendPort get port => _port.sendPort;

  /// Stops serving, once the isolate has ended.
  void close() => _port.close();

  Future<void> _handle(_Message message) async {
    switch (message) {
      case _Request(:final object, :final reply):
        try {
          reply.send(await access.objectRequest(object));
        } on ApiError catch (e) {
          reply.send(e);
        } on PluxException catch (e) {
          reply.send(e);
        } on Object catch (e) {
          // Only the type: nothing it says is known to be free of a
          // credential (SEC-092).
          reply.send(
            PluxException(
              PluxErrorCode.syncFailed,
              'the download could not be authenticated: ${e.runtimeType}',
            ),
          );
        }
      case _Answered(:final request, :final nonce, :final refused):
        access.objectAnswered(request, nonce: nonce, refused: refused);
      case _Wait(:final duration, :final reply):
        try {
          await waits.sleep(duration);
          reply.send(true);
        } on DownloadCancelled {
          reply.send(false);
        }
    }
  }
}

/// The background isolate's side of a [DevObjectServer].
final class DevObjectClient implements ObjectAccess {
  /// Creates the client of the server at [_server].
  const DevObjectClient(this._server);

  final SendPort _server;

  @override
  Future<ObjectRequest> objectRequest(StoredObject object) async {
    final answer = await _ask((reply) => _Request(object, reply));
    return switch (answer) {
      final ObjectRequest r => r,
      final ApiError e => throw e,
      _ => throw answer! as PluxException,
    };
  }

  @override
  void objectAnswered(
    ObjectRequest request, {
    String? nonce,
    bool refused = false,
  }) => _server.send(_Answered(request, nonce, refused));

  /// Waits for [duration], as the wait of a [Downloader]; throws
  /// [DownloadCancelled] when the downloads were given up.
  Future<void> sleep(Duration duration) async {
    final goesOn = await _ask((reply) => _Wait(duration, reply));
    if (goesOn != true) throw const DownloadCancelled();
  }

  Future<Object?> _ask(_Message Function(SendPort reply) message) async {
    final port = ReceivePort();
    _server.send(message(port.sendPort));
    try {
      return await port.first;
    } finally {
      port.close();
    }
  }
}
