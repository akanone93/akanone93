// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// The device's access to stored objects (DEP-041, SEC-021, ADR-0117 "Who
/// may download"): a release's public files are served to anyone, every
/// other file only to a device that may have it, which shows it with its
/// access token and a DPoP proof of that one `GET`.
///
/// The address of a request with credentials is made here, from the object's
/// hash and the configured server: a URL out of a manifest, which may name a
/// CDN or a storage service, is never one a token or a proof is sent to.
library;

import 'package:plux_flutter/src/store/release_store.dart' show ObjectKind;
import 'package:plux_flutter/src/sync/api_client.dart';
import 'package:plux_flutter/src/sync/device_auth.dart';

/// A stored object, named by its kind and its SHA-256 in lower-case hex.
typedef StoredObject = ({ObjectKind kind, String hash});

/// What one `GET` of a stored object with the device's credentials needs.
/// The proof is good for that request alone (RFC 9449 §4.2): every retry and
/// every resume asks for a request of its own.
final class ObjectRequest {
  /// Creates the request.
  const ObjectRequest(this.url, this.headers, this.token);

  /// The object's address on the configured server.
  final Uri url;

  /// `Authorization` and `DPoP`. They are credentials: never logged.
  final Map<String, String> headers;

  /// Which of the tokens this device has held [headers] carry, counted from
  /// one: a refusal then replaces that token and never a newer one.
  final int token;

  @override
  String toString() => 'ObjectRequest(${url.path}, [redacted])';
}

/// Authenticates the downloads of stored objects as this device.
///
/// The token and the key stay with whoever implements it. A download on
/// another isolate asks for each request and gets its two headers, never the
/// token's keeper or the key.
abstract interface class ObjectAccess {
  /// The next `GET` of [object]. Fails with an [ApiError] when the device
  /// gets no token, and with a `PluxException` when its key is unavailable.
  Future<ObjectRequest> objectRequest(StoredObject object);

  /// Tells what the server answered [request] with: the [nonce] its next
  /// proof carries, and whether the token was [refused], which makes the
  /// next request get a new one.
  void objectAnswered(
    ObjectRequest request, {
    String? nonce,
    bool refused = false,
  });
}

/// The [ObjectAccess] of the isolate that holds the device's token.
final class DeviceObjectAccess implements ObjectAccess {
  /// Creates the access over the device's [auth] and the [api] client, whose
  /// DPoP nonce it shares.
  DeviceObjectAccess({required this.api, required this.auth});

  /// The API client.
  final PluxApiClient api;

  /// The device's standing with the server.
  final DeviceAuth auth;

  DeviceToken? _token;
  var _tokens = 0;

  @override
  Future<ObjectRequest> objectRequest(StoredObject object) async {
    final token = await auth.token();
    if (!identical(token, _token)) {
      _token = token;
      _tokens++;
    }
    final number = _tokens;
    final (:url, :headers) = await api.objectRoute(
      token: token,
      kind: object.kind,
      hash: object.hash,
    );
    return ObjectRequest(url, headers, number);
  }

  @override
  void objectAnswered(
    ObjectRequest request, {
    String? nonce,
    bool refused = false,
  }) {
    api.noteNonce(nonce);
    // Requests run side by side: one refused after another has already
    // replaced the token says nothing about the new one.
    if (refused && request.token == _tokens && _token != null) {
      auth.forgetToken(_token);
      _token = null;
    }
  }
}
