// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// The device side of the dev-session channel (DEV-002, DEV-010, DEV-021,
/// ADR-0087): pairs with a session, opens its WebSocket, applies the dev
/// bundles and carries out the commands it sends, and streams the device's
/// events back, resuming after a reconnect.
///
/// The socket, the JSON and the event buffer live on a background isolate
/// (L-6); this library, on the UI isolate, builds the DPoP proofs, calls the
/// [DevBundleApplier] and the [DevCommandHandler], and posts events.
library;

import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:crypto/crypto.dart';
import 'package:flutter/foundation.dart';
import 'package:plux_flutter/src/devtools_api/dev_engine.dart';
import 'package:plux_flutter/src/devtools_api/dev_engine_isolate.dart';
import 'package:plux_flutter/src/devtools_api/dev_pairing_link.dart';
import 'package:plux_flutter/src/devtools_api/dev_session.dart';
import 'package:plux_flutter/src/errors/plux_exception.dart';
import 'package:plux_flutter/src/runtime_info.dart';
import 'package:plux_flutter/src/schema/limits.g.dart';
import 'package:plux_flutter/src/sync/api_client.dart';

export 'package:plux_flutter/src/devtools_api/dev_engine.dart'
    show DevEngineConfig, DevEngineHandle, DevEngineHost, DevSocketAuth;
export 'package:plux_flutter/src/devtools_api/dev_engine_isolate.dart'
    show DevEngineStarter;
export 'package:plux_flutter/src/devtools_api/dev_pairing_link.dart'
    show DevPairingCode, DevPairingCredential, DevPairingLink, DevSignInLink;

/// Where a paired device's link to its dev session stands (DEV-020).
enum DevLinkState {
  /// The first connection is being made.
  connecting,

  /// The socket is open: edits arrive and events go out.
  live,

  /// The socket was lost; the channel connects again with backoff.
  reconnecting,

  /// The channel closed for good: the session ended or cannot be reached.
  ended,
}

/// A paired device's channel to its dev session.
final class DevChannel implements DevEventSink {
  DevChannel._(
    this.sessionId,
    this.deviceId,
    this._engine,
    this._link,
    this._refused,
    this._applied,
  );

  /// The session this device joined.
  final String sessionId;

  /// The device's identifier inside the session.
  final String deviceId;

  final DevEngineHandle _engine;
  final ValueNotifier<DevLinkState> _link;
  final ValueNotifier<PluxException?> _refused;
  final ValueNotifier<int> _applied;

  /// Where the link to the session stands, for a status the developer sees.
  ValueListenable<DevLinkState> get link => _link;

  /// Why the last dev bundle was refused (a feature this runtime lacks, a
  /// signature it does not trust, a newer runtime it needs), or null once
  /// one applied: the host shows it, rather than waiting for a screen the
  /// refused bundle would have opened. Studio's console receives it too.
  ValueListenable<PluxException?> get refused => _refused;

  /// How many dev bundles arrived and were not refused: none tells a host
  /// still waiting for its first screen that Studio has sent nothing yet,
  /// rather than that the app has no entry screen (#247).
  ValueListenable<int> get applied => _applied;

  /// Pairs the device with the session of [pairing], a scanned link or a
  /// typed code, and starts the channel.
  ///
  /// Calls `DevSessionService.Pair` with [token] (DPoP-bound), then opens
  /// `wss://<server>/dev/socket` with the returned ticket and a proof of the
  /// device key, and sends the hello first. Applies bundles through
  /// [applier] and carries out commands through [commands]. The limits are
  /// the registry's `devtools.eventBytes`, `devtools.streamBufferEvents` and
  /// `devtools.streamBufferBytes`. The socket is made with [webSocketClient]
  /// (`PluxConfig.webSocketClient`) when the host gives one, as the runtime's
  /// other WebSockets are, else with `dart:io`'s default. [engine] replaces
  /// the background isolate; tests use it. Throws a [StateError] in a build without
  /// devtools (`DEV-050`) and a [FormatException] when the link's server is
  /// not the one [api] talks to; a code pairs against [api]'s server.
  static Future<DevChannel> pair(
    DevPairingCredential pairing, {
    required PluxApiClient api,
    required DeviceToken token,
    required DevBundleApplier applier,
    required DevCommandHandler commands,
    String deviceName = '',
    String platform = '',
    String runtimeVersion = PluxRuntimeInfo.version,
    Uint8List? attestation,
    int eventBytes = 65536,
    int streamBufferEvents = 5000,
    int streamBufferBytes = 8388608,
    DevEngineStarter? engine,
    HttpClient Function()? webSocketClient,
  }) async {
    if (!kPluxDevtools) {
      throw StateError('the dev channel is not part of this build');
    }
    final (server, pairingToken, pairingCode) = switch (pairing) {
      DevPairingLink(:final server, token: final t) => (server, t, ''),
      DevPairingCode(:final value) => (api.endpoint, '', value),
    };
    if (!_sameOrigin(server, api.endpoint)) {
      throw const FormatException(
        'the pairing server is not the server this app talks to',
      );
    }
    final request = _PairRequest(
      pairingToken,
      pairingCode,
      deviceName,
      platform,
      runtimeVersion,
      attestation,
    );
    final paired = await api.devPair(
      token,
      pairingToken: request.token,
      pairingCode: request.code,
      name: request.name,
      platform: request.platform,
      runtimeVersion: request.runtimeVersion,
      attestation: request.attestation,
    );
    final host = _UiHost(
      socketUrl: DevPairingLink.socketUrlOf(server),
      api: api,
      token: token,
      applier: applier,
      commands: commands,
      sessionId: paired.sessionId,
      deviceId: paired.deviceId,
      firstTicket: paired.socketTicket,
    );
    final config = DevEngineConfig(
      eventBytes: eventBytes,
      bufferEvents: streamBufferEvents,
      bufferBytes: streamBufferBytes,
      maxFrameBytes: PluxLimit.bundlePluginSize.defaultValue * 4 ~/ 3 + 65536,
      connectTimeoutMs: PluxLimit.dataRequestTimeout.defaultValue,
      backoffMinMs: PluxLimit.dataStreamBackoffMin.defaultValue,
      backoffMaxMs: PluxLimit.dataStreamBackoffMax.defaultValue,
    );
    final start =
        engine ??
        (webSocketClient == null
            ? startDevEngineIsolate
            : (DevEngineConfig c, DevEngineHost h) => startDevEngineIsolate(
                c,
                h,
                transport: devTransportWith(webSocketClient),
              ));
    final handle = await start(config, host);
    return DevChannel._(
      paired.sessionId,
      paired.deviceId,
      handle,
      host.link,
      host.refused,
      host.applied,
    );
  }

  @override
  void emit(Map<String, Object?> payload, {String? traceId}) {
    if (!kPluxDevtools) return;
    _engine.emit(payload, traceId: traceId);
  }

  @override
  String toString() => kPluxDevtools ? 'DevChannel($kDevCanary)' : '';

  /// Tries to connect again at once when the socket is waiting to, as when
  /// the app returns to the foreground; an open socket is left as it is.
  void reconnectNow() {
    if (!kPluxDevtools) return;
    _engine.reconnectNow();
  }

  /// Closes the socket and stops reconnecting.
  Future<void> close() async {
    await _engine.close();
    _link.value = DevLinkState.ended;
  }
}

bool _sameOrigin(Uri a, Uri b) =>
    a.scheme == b.scheme &&
    a.host.toLowerCase() == b.host.toLowerCase() &&
    a.port == b.port;

final class _PairRequest {
  const _PairRequest(
    this.token,
    this.code,
    this.name,
    this.platform,
    this.runtimeVersion,
    this.attestation,
  );
  final String token;
  final String code;
  final String name;
  final String platform;
  final String runtimeVersion;
  final Uint8List? attestation;
}

/// The UI isolate's side of the channel.
final class _UiHost implements DevEngineHost {
  _UiHost({
    required this.socketUrl,
    required this.api,
    required this.token,
    required this.applier,
    required this.commands,
    required this.sessionId,
    required this.deviceId,
    required this.firstTicket,
  });

  /// The URL of the server's dev socket.
  final Uri socketUrl;
  final PluxApiClient api;
  final DeviceToken token;
  final DevBundleApplier applier;
  final DevCommandHandler commands;
  final String sessionId;
  final String deviceId;

  /// The ticket Pair returned, used by the first connection only.
  String? firstTicket;

  /// Where the link stands, as the engine reports it.
  final ValueNotifier<DevLinkState> link = ValueNotifier(
    DevLinkState.connecting,
  );

  /// Why the last dev bundle was refused; null once one applied.
  final ValueNotifier<PluxException?> refused = ValueNotifier(null);

  /// How many dev bundles arrived and were not refused: none tells a host
  /// that is still waiting for its first screen that Studio has sent
  /// nothing yet, rather than that the app has no entry screen (#247).
  final ValueNotifier<int> applied = ValueNotifier(0);

  @override
  void connection({required bool open}) {
    if (link.value == DevLinkState.ended) return;
    link.value = open ? DevLinkState.live : DevLinkState.reconnecting;
  }

  @override
  Future<DevSocketAuth?> auth({required bool first}) async {
    var ticket = firstTicket;
    firstTicket = null;
    if (ticket == null) {
      // A ticket is presented once and the pairing token was consumed, so
      // a reconnect asks for a new ticket (DEV-021).
      try {
        ticket = await api.devRenewSocketTicket(
          token,
          sessionId: sessionId,
          deviceId: deviceId,
        );
      } on ApiError catch (e) {
        final permanent =
            e.status >= 400 &&
            e.status < 500 &&
            e.status != 408 &&
            e.status != 429;
        if (permanent) return null;
        rethrow;
      }
    }
    final url = socketUrl;
    // The proof names the upgrade's HTTP request and carries the nonce the
    // pairing or the ticket renewal just returned; without it the server
    // refuses the socket, and every retry the same way.
    final proof = await api.tokenlessProof(
      token,
      method: 'GET',
      uri: upgradeRequestUri(url),
    );
    return DevSocketAuth(url: url, ticket: ticket, proof: proof);
  }

  @override
  Future<List<Map<String, Object?>>> frame(Map<String, Object?> frame) async {
    if (frame['bundle'] case final Map<String, Object?> bundle) {
      return _bundle(bundle);
    }
    if (frame['command'] case final Map<String, Object?> command) {
      return [await _command(command)];
    }
    return const [];
  }

  Future<List<Map<String, Object?>>> _bundle(Map<String, Object?> frame) async {
    final watch = Stopwatch()..start();
    final manifest = _bytes(frame['manifest']);
    final sections = <String, Uint8List>{};
    if (frame['sections'] case final Map<Object?, Object?> raw) {
      for (final e in raw.entries) {
        sections['${e.key}'] = _bytes(e.value);
      }
    }
    final bundle = DevBundle(
      sequence: _int(frame['bundleSequence']),
      manifest: manifest,
      sections: sections,
      incompatibleScopes: _scopes(frame['incompatibleScopes']),
    );
    final DevApplyResult result;
    try {
      result = await applier.apply(bundle);
    } on PluxException catch (e) {
      return _applied(manifest, watch, DevApplyResult(error: e));
    }
    return _applied(manifest, watch, result);
  }

  List<Map<String, Object?>> _applied(
    Uint8List manifest,
    Stopwatch watch,
    DevApplyResult result,
  ) {
    final error = result.error;
    refused.value = result.refused ? error : null;
    if (!result.refused) applied.value += 1;
    return [
      {
        'hotApply': {
          'bundleSha256': sha256.convert(manifest).toString(),
          'pagesApplied': result.pagesApplied,
          'scopesReset': result.scopesReset,
          'applyMicros': '${watch.elapsedMicroseconds}',
        },
      },
      if (error != null)
        {
          'error': {
            'error': {
              'code': error.code.id,
              'reason': error.code.reason,
              'message': error.message,
            },
          },
        },
    ];
  }

  Future<Map<String, Object?>> _command(Map<String, Object?> frame) async {
    final id = frame['commandId'] as String? ?? '';
    final command = frame['command'];
    Map<String, Object?> result;
    try {
      result = await commands.handle(
        command is Map<String, Object?> ? command : const {},
      );
    } on PluxException catch (e) {
      result = {
        'status': 'DEV_COMMAND_STATUS_FAILED',
        'error': {
          'code': e.code.id,
          'reason': e.code.reason,
          'message': e.message,
        },
      };
    }
    return {
      'commandResult': {...result, 'commandId': id},
    };
  }

  @override
  Future<void> closed({String? endedCode}) async {
    link.value = DevLinkState.ended;
    if (endedCode != null) await applier.discard();
  }
}

Uint8List _bytes(Object? v) => v is String ? base64.decode(v) : Uint8List(0);

/// The state scopes a frame marks incompatible, by page ID, from the proto3
/// JSON of `DevBundleFrame.incompatible_scopes`
/// (`{"<page>": {"scopes": ["page.count"]}}`). An entry of another form
/// names no scope and is left out.
Map<String, List<String>> _scopes(Object? v) => {
  if (v is Map<Object?, Object?>)
    for (final e in v.entries)
      if ((e.key, e.value) case (
        final String page,
        {'scopes': final List<Object?> scopes},
      ))
        page: [...scopes.whereType<String>()],
};

int _int(Object? v) => switch (v) {
  int() => v,
  String() => int.tryParse(v) ?? 0,
  _ => 0,
};

/// The HTTP request that opens the WebSocket [socket]: `https` for `wss`,
/// `http` for `ws`. A DPoP proof names the HTTP request it is sent with
/// (RFC 9449 §4.2, `htu`), and a WebSocket opens with an HTTP GET, so the
/// dev socket's proof carries this URI; the server accepts only `http` and
/// `https` there and refuses a `wss` one.
Uri upgradeRequestUri(Uri socket) => switch (socket.scheme) {
  'wss' => socket.replace(scheme: 'https'),
  'ws' => socket.replace(scheme: 'http'),
  _ => socket,
};
