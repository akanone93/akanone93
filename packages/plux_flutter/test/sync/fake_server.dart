// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// An in-process stand-in for the device side of the Plux server: the
/// ConnectRPC JSON calls a device makes, signed manifests with a per-device
/// plan, and content-addressed objects with range requests — plus knobs
/// that inject the failures of QA-009.
library;

import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:crypto/crypto.dart';
import 'package:cryptography/cryptography.dart' show SimpleKeyPair;
import 'package:cryptography/dart.dart';
import 'package:plux_flutter/src/assets/assets.dart';
import 'package:plux_flutter/src/bundle/container.dart';
import 'package:plux_flutter/src/data/live_config.dart';
import 'package:plux_flutter/src/errors/plux_exception.dart' show PluxErrorCode;
import 'package:plux_flutter/src/security/content_key.dart';
import 'package:plux_flutter/src/security/device_keys.dart' show EcPublicKey;
import 'package:plux_flutter/src/sync/api_client.dart' show installedDigest;
import 'package:plux_flutter/src/verify/jcs.dart';
import 'package:plux_flutter/src/verify/manifest.dart';

import 'confidential_support.dart';
import 'fake_metadata.dart';

/// The compiled golden bundles and the Go deltas between them.
final class Goldens {
  Goldens._(this.bundles, this.deltas);

  /// Reads `schema/testdata`.
  factory Goldens.load() {
    Uint8List read(String name) =>
        File('../../schema/testdata/bundles/$name').readAsBytesSync();
    final bundles = {
      for (final n in [
        'loan-calculator/demo.pxb',
        'loan-calculator/loans.pxb',
        'routing/routing.pxb',
        'routing/nav.pxb',
        'features/features.pxb',
        'features/tasks.pxb',
        'widgets/widgets.pxb',
        'widgets/gallery.pxb',
        'state/state.pxb',
        'state/notes.pxb',
        'triggers/triggers.pxb',
        'triggers/lab.pxb',
      ])
        n: read(n),
    };
    final json = jsonDecode(
      File('../../schema/testdata/delta/vectors.json').readAsStringSync(),
    ) as Map<String, Object?>;
    final deltas = <String, Uint8List>{};
    for (final v
        in (json['vectors']! as List<Object?>).cast<Map<String, Object?>>()) {
      final name = v['name']! as String;
      if (name.startsWith('compiled-loan-calculator/')) {
        deltas[name] = base64.decode(v['delta']! as String);
      }
    }
    return Goldens._(bundles, deltas);
  }

  /// Bundles by path under `schema/testdata/bundles`.
  final Map<String, Uint8List> bundles;

  /// Deltas by vector name.
  final Map<String, Uint8List> deltas;

  /// The bundle hash of a golden, hexadecimal.
  static String hashOf(Uint8List b) => hexEncode(b.sublist(16, 48));
}

/// A release the server serves: the app bundle and plugins by key.
final class FakeRelease {
  /// Creates a release.
  FakeRelease(
    this.sequence,
    this.app,
    this.plugins, {
    this.killSwitches = const [],
    this.appKillSwitch = false,
    this.message = '',
    this.mandatory = false,
    this.ussd,
    this.requiredFeatures = const ['pxl.v1'],
    this.sealed,
  });

  /// Its sequence.
  final int sequence;

  /// The app bundle.
  final Uint8List app;

  /// Plugin bundles by key.
  final Map<String, Uint8List> plugins;

  /// Kill switches.
  final List<String> killSwitches;

  /// Whether all Plux content is switched off.
  final bool appKillSwitch;

  /// The message shown while a switch is on.
  final String message;

  /// Whether it is mandatory.
  final bool mandatory;

  /// The manifest's `ussd` member, when it has one (USSD-036).
  final Map<String, Object?>? ussd;

  /// The features the manifest names for every bundle.
  final List<String> requiredFeatures;

  /// When set, the release is confidential: the manifest names these sealed
  /// bundles instead of [app] and [plugins], and the response carries the
  /// content key wrapped for the key-agreement key the device registered
  /// (SEC-053).
  final SealedRelease? sealed;
}

/// What the next request to a path suffers.
sealed class Fault {
  const Fault();
}

/// Answer with [status] and an optional `Retry-After`.
final class StatusFault extends Fault {
  /// Creates the fault.
  const StatusFault(
    this.status, {
    this.retryAfter,
    this.code = 'unavailable',
    this.headers = const {},
  });

  /// The status.
  final int status;

  /// The Connect error code of the answer.
  final String code;

  /// The header value.
  final String? retryAfter;

  /// Other headers of the answer.
  final Map<String, String> headers;
}

/// Send the first [bytes] of the body, then close the connection.
final class DropFault extends Fault {
  /// Creates the fault.
  const DropFault(this.bytes);

  /// Bytes sent before the drop.
  final int bytes;
}

/// Send the body with one byte flipped.
final class CorruptFault extends Fault {
  /// Creates the fault.
  const CorruptFault();
}

/// A request of a stored object, as the server received it.
final class SeenObject {
  /// Creates the record.
  const SeenObject(this.path, this.authorization, this.proof, this.range);

  /// The object's path.
  final String path;

  /// The `Authorization` header, if any.
  final String? authorization;

  /// The `DPoP` header, if any.
  final String? proof;

  /// The `Range` header, if any.
  final String? range;

  /// Whether it carried credentials of any kind.
  bool get asDevice => authorization != null || proof != null;

  /// The access token it carried.
  String get token => authorization!.substring('DPoP '.length);

  /// The claims of its proof (the fake checks no signature).
  Map<String, Object?> get claims => jsonDecode(
    utf8.decode(base64Url.decode(base64Url.normalize(proof!.split('.')[1]))),
  ) as Map<String, Object?>;
}

/// The fake server.
final class FakePluxServer {
  FakePluxServer._(this._server, this._key, this.publicKey, this.keyId);

  /// Starts a server on the loopback interface.
  static Future<FakePluxServer> start({String appId = app}) async {
    final key = await DartEd25519(sha512: const DartSha512())
        .newKeyPairFromSeed(List.filled(32, 9));
    final pub = Uint8List.fromList((await key.extractPublicKey()).bytes);
    final s = FakePluxServer._(
      await HttpServer.bind(InternetAddress.loopbackIPv4, 0),
      key,
      pub,
      sha256.convert(pub).toString().substring(0, 32),
    )..appId = appId;
    s._server.listen(s._handle);
    for (final f in fixtureAssets()) {
      s.serveObject('assets', f);
    }
    return s;
  }

  /// The asset files of the conformance projects, which their golden
  /// bundles index: the uploaded ones, the icon fonts the compiler made,
  /// and the variants the server's asset job would make.
  static List<Uint8List> fixtureAssets() => [
    for (final e in Directory(
      '../../schema/testdata/documents',
    ).listSync(recursive: true))
      if (e is File &&
          e.path.contains('/assets/') &&
          !e.path.endsWith('index.json'))
        e.readAsBytesSync(),
    for (final e in Directory(
      '../../schema/testdata/bundles',
    ).listSync(recursive: true))
      if (e is File &&
          (e.path.contains('/icons/') || e.path.contains('/variants/')))
        e.readAsBytesSync(),
  ];

  final HttpServer _server;
  final SimpleKeyPair _key;

  /// The signing key's public half.
  final Uint8List publicKey;

  /// Its key ID.
  final String keyId;

  /// The key as the app embeds it.
  TrustedKey get trustedKey => TrustedKey(
    keyId: keyId,
    algorithm: 'ed25519',
    role: 'targets',
    publicKey: publicKey,
  );

  /// The server's base URL.
  Uri get endpoint => Uri.parse('http://127.0.0.1:${_server.port}/');

  /// Answers a request itself, before anything here does, and says whether
  /// it did: a dev session's pairing and socket.
  Future<bool> Function(HttpRequest request)? intercept;

  /// The app this server serves.
  String appId = app;

  /// The app, environment and channel it serves unless told otherwise.
  static const app = 'app_fake',
      environment = 'production',
      channel = 'production';

  /// The release it serves; null answers 404, as for a wrong channel.
  FakeRelease? release;

  /// Answers "no release", as the server does for a channel nothing was
  /// published to (SYN-016).
  bool noRelease = false;

  /// The update metadata it serves, when its environment has a root
  /// (SEC-050); the manifest then carries the targets version.
  FakeMetadata? metadata;

  /// The signed control document `GetSignedControl` serves (SYN-060), or
  /// null for none, and its ETag.
  Uint8List? controlFile;
  String controlEtag = '"c1"';

  /// The `If-None-Match` of every control request, in order.
  final List<String> controlAsked = [];

  /// Deltas it can serve, by `from→to` bundle hashes.
  final Map<String, Uint8List> deltas = {};

  /// Faults to inject, per request path, in order.
  final Map<String, List<Fault>> faults = {};

  /// Every request path, in order.
  final List<String> requests = [];

  /// The `Authorization` and `DPoP` headers of every request that sent
  /// them, for tests that look for them elsewhere (SEC-072).
  final List<String> credentialsSeen = [];

  /// `Range` headers of object requests.
  final List<String> ranges = [];

  /// The paths of the objects that are not public (DEP-041, ADR-0117): a
  /// request without credentials is told they do not exist, one with the
  /// device's token and a valid proof of this very request is served.
  final Set<String> privateObjects = {};

  /// The private objects this device may not have either.
  final Set<String> deniedObjects = {};

  /// Every request of a stored object, in order.
  final List<SeenObject> objectRequests = [];

  /// When set, the nonce the proof of a private object's request must carry
  /// (RFC 9449 §8.2); every answer to such a request names it.
  String? objectNonce;

  /// The proofs' `jti` seen: a second use of one is a replay.
  final Set<Object?> _jtis = {};

  /// Which tokens are good for objects: raising it ends those issued before.
  int tokenGeneration = 0;

  /// When set, the private object whose next request with credentials finds
  /// that its token has ended.
  String? tokenEndsAt;

  /// Token exchanges answered.
  int tokensIssued = 0;

  /// When set, where the manifest says its bundles and deltas are, instead
  /// of on this server: a CDN or a storage service.
  Uri? storage;

  /// Bytes of each manifest response body.
  final List<int> manifestResponseSizes = [];

  /// Bytes of each manifest request body, as sent.
  final List<int> manifestRequestSizes = [];

  /// When the manifest expires.
  DateTime expires = DateTime.utc(2100);

  /// Devices registered.
  int registrations = 0;

  /// Whether a confidential release is served without its content key.
  bool withholdContentKey = false;

  /// When set, the release sequence the content key is wrapped for instead
  /// of the manifest's.
  int? contentKeySequence;

  /// The key-agreement key of the last registration, if it sent one.
  EcPublicKey? agreementKey;

  /// Registration challenges issued.
  int challenges = 0;

  /// Telemetry events received, in the order they arrived.
  final List<Map<String, Object?>> events = [];

  /// Re-attestations received (SEC-006).
  int reattestations = 0;

  /// Paths of requests whose body came compressed with gzip.
  final List<String> compressedRequests = [];

  /// Whether tokens are refused as for an unknown device.
  bool forgetDevices = false;

  /// The assurance level the token responses name (SEC-007).
  String assuranceLevel = 'AL0';

  /// When set, the lowest level GetManifest accepts: below it the server
  /// answers `PLX-6002` (SEC-007).
  String? syncMinimum;

  /// Whether the signed manifest pins a security configuration (SEC-182).
  bool pinsConfig = false;

  /// The configuration version the manifest pins.
  int configVersion = 0;

  /// The device document at [configVersion].
  Map<String, Object?> configDocument = {};

  /// The merge patch from a device's version to [configVersion], by that
  /// version; a device whose version has none gets no patch.
  final Map<int, Object?> configPatches = {};

  /// Device versions the server cannot patch from: the answer says so.
  final Set<int> configFullRequiredFor = {};

  /// Hashes (hex) the manifest pins instead of the document's, one per
  /// manifest served, until used up.
  final List<String> wrongConfigHashes = [];

  /// The `configVersion` of each manifest request, in order.
  final List<Object?> configVersionsSeen = [];

  /// The `deviceTargeting` member of every manifest request (REL-051).
  final List<Object?> deviceTargetingSeen = [];

  /// Every push token registered, in order; null for a deletion (SYN-060).
  final List<Map<String, Object?>?> pushTokens = [];

  /// What a registration of a push token is answered with.
  (int, Map<String, Object?>) pushTokenAnswer = (200, const {});

  /// The body of every installed-release report (SEC-142).
  final List<Map<String, Object?>> installedReports = [];

  /// Whether `GatewayService.Call` answers (DAT-095, DAT-096); off, it is
  /// not found, as for a server without a gateway.
  bool gatewayEnabled = false;

  /// The `live` values `ConfigService.GetLiveConfig` returns, in the form
  /// of the API: key, type, value, strict (DAT-094).
  List<Map<String, Object?>> liveValues = [];

  /// The version of [liveValues].
  int liveVersion = 1;

  /// The epoch of the app and environment, which every gateway response
  /// carries in `Plux-Config-Epoch` (DAT-095).
  int liveEpoch = 1;

  /// `GetLiveConfig` calls answered.
  int liveFetches = 0;

  /// While set, a gateway call naming a version below this one is refused
  /// with the code of a stale configuration version (DAT-096).
  int? refuseBelowVersion;

  /// The `Plux-Config-Version` of each gateway call, in order; null when
  /// the call sent none.
  final List<int?> gatewayVersions = [];

  /// The body of each gateway call that was served or refused, in order.
  final List<Map<String, Object?>> gatewayBodies = [];

  /// Stops the server.
  Future<void> close() => _server.close(force: true);

  /// Signs a bundle hash as publish does, for baselines (ADR-0004).
  Future<String> signHash(Uint8List hash) async => base64.encode(
    (await DartEd25519(
      sha512: const DartSha512(),
    ).sign(hash, keyPair: _key)).bytes,
  );

  /// A baseline as `plux pull` writes it, signed with this server's key.
  Future<Map<String, Uint8List>> baseline(
    int sequence,
    Uint8List app,
    Map<String, Uint8List> plugins,
  ) async {
    final files = <String, Uint8List>{};
    final entries = <Map<String, Object?>>[];
    for (final MapEntry(:key, :value) in {'': app, ...plugins}.entries) {
      final file = 'bundles/${key.isEmpty ? '_app' : key}.pxb';
      files[file] = value;
      entries.add({
        'plugin': key,
        'version': sequence,
        'sha256': Goldens.hashOf(value),
        'file': file,
        'keyId': keyId,
        'algorithm': 'ed25519',
        'signature': await signHash(value.sublist(16, 48)),
      });
    }
    // The asset files the bundles index, as pull writes them: never one
    // delivered on demand (AST-005, ADR-0122).
    final assets = <Map<String, Object?>>[];
    final wanted = {
      for (final b in [app, ...plugins.values])
        for (final a in assetsOf(BundleContainer.parse(b)))
          if (!a.onDemand) ...preferredFiles(a, AssetDevice.plain).take(1),
    };
    for (final path in _objects.keys) {
      final h = path.split('/').last;
      if (path.startsWith('/v1/objects/assets/') && wanted.contains(h)) {
        files['assets/$h'] = _objects[path]!;
        assets.add({'sha256': h, 'file': 'assets/$h'});
      }
    }
    files['baseline.json'] = Uint8List.fromList(
      utf8.encode(
        jsonEncode({
          'app': app_,
          'environment': environment,
          'channel': channel,
          'releaseSequence': sequence,
          'bundles': entries,
          'assets': assets,
        }),
      ),
    );
    return files;
  }

  static const app_ = app;

  final Map<String, Uint8List> _objects = {};

  /// Serves [data] under its SHA-256 as `kind` and returns its path.
  String serveObject(String kind, Uint8List data, {String? name}) {
    final h = name ?? sha256.convert(data).toString();
    final path = '/v1/objects/$kind/${h.substring(0, 2)}/$h';
    _objects[path] = data;
    return path;
  }

  /// Registers the delta between two bundles.
  void addDelta(Uint8List from, Uint8List to, Uint8List delta) {
    deltas['${Goldens.hashOf(from)}→${Goldens.hashOf(to)}'] = delta;
  }

  /// The answer to a request of the private object at [seen] that is not
  /// the object: its status and `WWW-Authenticate` error; null to serve it.
  (int, String?)? _refusal(SeenObject seen) {
    if (!seen.asDevice) return (404, null);
    final auth = seen.authorization;
    if (auth == null || !auth.startsWith('DPoP ') || seen.proof == null) {
      return (401, 'invalid_token');
    }
    if (tokenEndsAt == seen.path) {
      tokenEndsAt = null;
      tokenGeneration++;
    }
    if (!seen.token.endsWith(_tokenSuffix)) return (401, 'invalid_token');
    final claims = seen.claims;
    final ath = base64Url
        .encode(sha256.convert(utf8.encode(seen.token)).bytes)
        .replaceAll('=', '');
    if (claims['htm'] != 'GET' ||
        claims['htu'] != endpoint.resolve(seen.path).toString() ||
        claims['ath'] != ath ||
        !_jtis.add(claims['jti'])) {
      return (401, 'invalid_dpop_proof');
    }
    if (objectNonce != null && claims['nonce'] != objectNonce) {
      return (401, 'use_dpop_nonce');
    }
    return deniedObjects.contains(seen.path) ? (404, null) : null;
  }

  String get _tokenSuffix => tokenGeneration == 0 ? '' : '_g$tokenGeneration';

  Future<void> _handle(HttpRequest req) async {
    requests.add(req.uri.path);
    if (await intercept?.call(req) ?? false) return;
    SeenObject? seen;
    if (req.uri.path.startsWith('/v1/objects/')) {
      objectRequests.add(
        seen = SeenObject(
          req.uri.path,
          req.headers.value('authorization'),
          req.headers.value('dpop'),
          req.headers.value('range'),
        ),
      );
    }
    final queued = faults[req.uri.path];
    final fault = queued == null || queued.isEmpty ? null : queued.removeAt(0);
    final res = req.response;
    if (fault is StatusFault) {
      res.statusCode = fault.status;
      if (fault.retryAfter != null) {
        res.headers.set('Retry-After', fault.retryAfter!);
      }
      fault.headers.forEach(res.headers.set);
      res.headers.contentType = ContentType.json;
      res.write(jsonEncode({'code': fault.code, 'message': 'injected'}));
      await res.close();
      return;
    }
    if (req.method == 'POST') {
      final raw = await req.fold<List<int>>([], (a, b) => a..addAll(b));
      final gzipped = req.headers.value('content-encoding') == 'gzip';
      if (gzipped) compressedRequests.add(req.uri.path);
      if (req.uri.path.endsWith('GetManifest')) {
        manifestRequestSizes.add(raw.length);
      }
      final body = jsonDecode(
        utf8.decode(gzipped ? gzip.decode(raw) : raw),
      ) as Map<String, Object?>;
      final out = await _rpc(req.uri.path, body, req.headers);
      res.statusCode = out.$1;
      res.headers.contentType = ContentType.json;
      if (req.uri.path == '/plux.v1.GatewayService/Call') {
        res.headers.set(pluxConfigEpochHeader, '$liveEpoch');
      }
      final text = jsonEncode(out.$2);
      if (req.uri.path.endsWith('GetManifest')) {
        manifestResponseSizes.add(utf8.encode(text).length);
      }
      res.write(text);
      await res.close();
      return;
    }
    if (seen != null && privateObjects.contains(seen.path)) {
      final nonce = objectNonce;
      if (seen.asDevice && nonce != null) res.headers.set('DPoP-Nonce', nonce);
      if (_refusal(seen) case (final status, final error)?) {
        res.statusCode = status;
        if (error != null) {
          res.headers.set('WWW-Authenticate', 'DPoP error="$error"');
        }
        await res.close();
        return;
      }
    }
    final meta = metadata;
    final named = meta == null
        ? null
        : RegExp('^/v1/metadata/${meta.environmentId}/(.+)\$')
              .firstMatch(req.uri.path);
    final data = named == null ? _objects[req.uri.path] : meta!.files[named[1]];
    if (data == null) {
      res.statusCode = 404;
      await res.close();
      return;
    }
    var body = data;
    if (fault is CorruptFault) {
      body = Uint8List.fromList(data)..[data.length ~/ 2] ^= 0xff;
    }
    final range = req.headers.value('range');
    var start = 0;
    if (range != null) {
      ranges.add(range);
      start = int.parse(RegExp(r'bytes=(\d+)-').firstMatch(range)![1]!);
      if (start >= body.length) {
        res.statusCode = 416;
        await res.close();
        return;
      }
      res.statusCode = 206;
      res.headers.set(
        'Content-Range',
        'bytes $start-${body.length - 1}/${body.length}',
      );
    }
    final slice = Uint8List.sublistView(body, start);
    if (fault is DropFault) {
      // Promise the whole body, send part of it, and cut the connection.
      final socket = await res.detachSocket(writeHeaders: false);
      socket
        ..write(
          'HTTP/1.1 ${range == null ? '200 OK' : '206 Partial Content'}\r\n',
        )
        ..write('Content-Length: ${slice.length}\r\n')
        ..write('Content-Type: application/octet-stream\r\n\r\n')
        ..add(Uint8List.sublistView(slice, 0, fault.bytes));
      await socket.flush();
      socket.destroy();
      return;
    }
    res.headers.contentLength = slice.length;
    res.add(slice);
    await res.close();
  }

  Future<(int, Map<String, Object?>)> _rpc(
    String path,
    Map<String, Object?> body,
    HttpHeaders headers,
  ) async {
    // As the server does: a device token is a DPoP token, and a request
    // with it carries a proof (the fake does not check the signature).
    final auth = headers.value('authorization');
    credentialsSeen.addAll([?auth, ?headers.value('dpop')]);
    final authed =
        auth != null &&
        auth.startsWith('DPoP plux_dat_') &&
        headers.value('dpop') != null;
    switch (path) {
      case '/plux.v1.DeviceService/CreateRegistrationChallenge':
        challenges++;
        return (
          200,
          {
            'challenge': base64.encode(List.filled(32, challenges)),
            'expiresAt': '2100-01-01T00:00:00Z',
          },
        );
      case '/plux.v1.DeviceService/RegisterAttestedDevice':
        registrations++;
        final jwk = body['keyAgreementPublicKeyJwk'] as String?;
        if (jwk != null) {
          final j = jsonDecode(
            utf8.decode(base64.decode(jwk)),
          ) as Map<String, Object?>;
          Uint8List coord(Object? v) =>
              base64Url.decode(base64Url.normalize(v! as String));
          agreementKey = EcPublicKey(coord(j['x']), coord(j['y']));
        }
        return (
          200,
          {
            'device': {'id': 'dev_$registrations'},
          },
        );
      case '/plux.v1.TokenService/RefreshDeviceToken':
        if (auth != null || headers.value('dpop') == null) {
          return (401, {'code': 'unauthenticated', 'message': 'no proof'});
        }
        if (forgetDevices) {
          forgetDevices = false;
          return (
            401,
            {'code': 'unauthenticated', 'message': 'unknown device'},
          );
        }
        tokensIssued++;
        return (
          200,
          {
            'accessToken': 'plux_dat_${body['deviceId']}$_tokenSuffix',
            'expiresAt': '2100-01-01T00:00:00Z',
            'tokenType': 'DPoP',
            'assuranceLevel': assuranceLevel,
          },
        );
      case '/plux.v1.DeviceService/RegisterPushToken':
        if (!authed) {
          return (401, {'code': 'unauthenticated', 'message': 'no token'});
        }
        pushTokens.add(body);
        return pushTokenAnswer;
      case '/plux.v1.DeviceService/ClearPushToken':
        pushTokens.add(null);
        return (200, <String, Object?>{});
      case '/plux.v1.DeviceService/ReportInstalled':
        installedReports.add(body);
        return (200, <String, Object?>{});
      case '/plux.v1.DeviceService/ReattestDevice':
        reattestations++;
        return (200, <String, Object?>{});
      case '/plux.v1.TelemetryService/IngestEvents':
        if (!authed) {
          return (401, {'code': 'unauthenticated', 'message': 'no token'});
        }
        final batch = (body['events']! as List<Object?>)
            .cast<Map<String, Object?>>();
        events.addAll(batch);
        if (body['installed'] case final Map<String, Object?> installed) {
          installedReports.add(installed);
        }
        return (200, {'accepted': batch.length});
      case '/plux.v1.ConfigService/GetLiveConfig':
        if (!authed) {
          return (401, {'code': 'unauthenticated', 'message': 'no token'});
        }
        liveFetches++;
        return (
          200,
          {
            'version': '$liveVersion',
            'epoch': '$liveEpoch',
            'values': liveValues,
          },
        );
      case '/plux.v1.GatewayService/Call' when gatewayEnabled:
        if (!authed) {
          return (401, {'code': 'unauthenticated', 'message': 'no token'});
        }
        final sent = int.tryParse(headers.value(pluxConfigVersionHeader) ?? '');
        gatewayVersions.add(sent);
        gatewayBodies.add(body);
        if (refuseBelowVersion case final floor? when (sent ?? 0) < floor) {
          return (
            403,
            {
              'code': 'failed_precondition',
              'message':
                  'PLX-${PluxErrorCode.liveConfigStale.code}: a strict value changed',
            },
          );
        }
        return (
          200,
          {
            'status': 200,
            'headers': {'Content-Type': 'application/json'},
            'body': base64.encode(utf8.encode('{"ok":true}')),
          },
        );
      case '/plux.v1.ManifestService/GetRootKeys':
        if (!authed || (metadata == null && controlFile == null)) {
          return (401, {'code': 'unauthenticated', 'message': 'no token'});
        }
        if (metadata == null) {
          return (200, {'keys': <Object?>[], 'roots': <Object?>[]});
        }
        return (
          200,
          metadata!.rootKeys(int.parse(body['sinceRootVersion']! as String)),
        );
      case '/plux.v1.ManifestService/GetSignedControl':
        if (!authed) {
          return (401, {'code': 'unauthenticated', 'message': 'no token'});
        }
        final file = controlFile;
        if (file == null) {
          return (404, {'code': 'not_found', 'message': 'no control document'});
        }
        final held = body['ifNoneMatch'] as String? ?? '';
        controlAsked.add(held);
        if (held == controlEtag) {
          return (200, {'notModified': true, 'etag': controlEtag});
        }
        return (200, {'etag': controlEtag, 'signed': base64.encode(file)});
      case '/plux.v1.ManifestService/GetManifest':
        if (!authed) {
          return (401, {'code': 'unauthenticated', 'message': 'no token'});
        }
        if (syncMinimum case final minimum?
            when assuranceLevel.compareTo(minimum) < 0) {
          return (
            403,
            {
              'code': 'permission_denied',
              'message':
                  'PLX-6002: syncing needs assurance $minimum, and this '
                  'device has $assuranceLevel',
            },
          );
        }
        if (noRelease) {
          return (200, {'noRelease': true});
        }
        if (release == null) {
          return (404, {'code': 'not_found', 'message': 'no release'});
        }
        return (200, await _manifest(body));
    }
    return (404, {'code': 'unimplemented', 'message': path});
  }

  Future<Map<String, Object?>> _manifest(Map<String, Object?> req) async {
    final r = release!;
    final sealed = r.sealed;
    Uint8List appBytes() => sealed?.bundles[''] ?? r.app;
    Uint8List pluginBytes(String key) =>
        sealed?.bundles[key] ?? r.plugins[key]!;
    configVersionsSeen.add(req['configVersion']);
    deviceTargetingSeen.add(req['deviceTargeting']);
    final deviceConfig = int.parse('${req['configVersion'] ?? 0}');
    final installed = {
      for (final i
          in (req['installed']! as List<Object?>).cast<Map<String, Object?>>())
        i['key']! as String: (i['sha256']! as String).replaceFirst(
          'sha256:',
          '',
        ),
    };
    // As the server does: the ETag names the manifest; "not modified"
    // needs the device to hold exactly its bundles, by list or by digest,
    // and a digest that does not match asks for the list (NFR-006).
    final etag =
        '"${sha256.convert(utf8.encode('${r.sequence}|${r.killSwitches}|${r.appKillSwitch}|$configVersion')).toString().substring(0, 16)}"';
    final targets = {
      '': Goldens.hashOf(appBytes()),
      for (final key in r.plugins.keys) key: Goldens.hashOf(pluginBytes(key)),
    };
    final digest = req['installedDigest'] as String?;
    final holds = digest != null
        ? digest == base64.encode(installedDigest(targets))
        : targets.length == installed.length &&
              targets.entries.every((e) => installed[e.key] == e.value);
    if (req['ifNoneMatch'] == etag &&
        holds &&
        (!pinsConfig || deviceConfig == configVersion)) {
      return {'notModified': true, 'etag': etag};
    }
    if (digest != null) return {'installedRequired': true, 'etag': etag};
    Map<String, Object?> bundleJson(Uint8List b) => {
      'hash': 'sha256:${Goldens.hashOf(b)}',
      'size': b.length,
      'requiredFeatures': [
        ...r.requiredFeatures,
        if (sealed != null) confidentialFeature,
      ]..sort(),
      'minRuntime': '0.1.0',
    };
    final signedDoc = {
      'type': 'manifest',
      'specVersion': 1,
      'role': 'targets',
      'app': appId,
      'environment': environment,
      'channel': channel,
      'releaseSequence': r.sequence,
      'issuedAt': '2026-09-28T00:00:00Z',
      'expires': expires.toUtc().toIso8601String().replaceFirst('.000', ''),
      'appBundle': bundleJson(appBytes()),
      'plugins': [
        for (final key in (r.plugins.keys.toList()..sort()))
          {'key': key, 'version': r.sequence, ...bundleJson(pluginBytes(key))},
      ],
      'control': {
        'killSwitches': r.killSwitches,
        'appKillSwitch': r.appKillSwitch,
        'mandatory': r.mandatory,
        'message': r.message,
      },
      'experiments': <Object?>[],
      'ussd': ?r.ussd,
      if (metadata != null) 'version': metadata!.targetsVersion,
      if (pinsConfig)
        'config': {
          'version': configVersion,
          'sha256': wrongConfigHashes.isNotEmpty
              ? wrongConfigHashes.removeAt(0)
              : sha256
                    .convert(utf8.encode(canonicalJson(configDocument)))
                    .toString(),
        },
    };
    final signed = utf8.encode(canonicalJson(signedDoc));
    final sig = await DartEd25519(sha512: const DartSha512())
        .sign(signed, keyPair: _key);
    Map<String, Object?> descriptor(String key, Uint8List b) {
      final hash = Goldens.hashOf(b);
      String at(String path) => storage?.resolve(path).toString() ?? path;
      final full = at(serveObject('bundles', b, name: hash));
      final have = installed[key];
      Map<String, Object?> step;
      if (have == hash) {
        step = {'action': 'keep'};
      } else if (sealed == null &&
          have != null &&
          deltas.containsKey('$have→$hash')) {
        final d = deltas['$have→$hash']!;
        step = {
          'action': 'delta',
          'from': 'sha256:$have',
          'url': at(serveObject('deltas', d)),
          'size': '${d.length}',
        };
      } else {
        step = {'action': 'full', 'url': full, 'size': '${b.length}'};
      }
      return {
        'sha256': 'sha256:$hash',
        'size': '${b.length}',
        'url': full,
        'sync': step,
      };
    }

    final patch = configPatches[deviceConfig];
    final device = agreementKey;
    final wrapped = sealed == null || device == null || withholdContentKey
        ? null
        : await wrapContentKeyFor(
            sealed.contentKey,
            device,
            infoFor(
              'dev_$registrations',
              app,
              environment,
              contentKeySequence ?? r.sequence,
            ),
          );
    return {
      'etag': etag,
      if (wrapped != null)
        'contentKey': {
          'ephemeralPublicKey': base64.encode(wrapped.ephemeralPublicKey),
          'wrappedKey': base64.encode(wrapped.wrappedKey),
        },
      if (pinsConfig && deviceConfig != configVersion && patch != null)
        'configPatch': base64.encode(utf8.encode(jsonEncode(patch))),
      if (pinsConfig && configFullRequiredFor.contains(deviceConfig))
        'configFullRequired': true,
      'manifest': {
        'appId': appId,
        'releaseSequence': '${r.sequence}',
        'signed': base64.encode(signed),
        if (metadata != null) 'metadata': metadata!.reference,
        'signatures': [
          {
            'keyId': keyId,
            'algorithm': 'ed25519',
            'signature': base64.encode(sig.bytes),
          },
        ],
        'appBundle': descriptor('', appBytes()),
        'plugins': [
          for (final key in r.plugins.keys)
            {
              'key': key,
              'version': '${r.sequence}',
              'bundle': descriptor(key, pluginBytes(key)),
            },
        ],
      },
    };
  }
}
