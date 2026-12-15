// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// [Attestation] over the `dev.plux/runtime` platform channel (SEC-002,
/// SEC-003, SEC-008, ADR-0012 §Registration).
///
/// Android answers with a Play Integrity standard-request token whose
/// request hash is the binding hash; the Key Attestation chain comes from
/// the DPoP key's creation. iOS generates an App Attest key, keeps its
/// identifier in the platform's secret store for later assertions (SEC-025)
/// and attests it over the binding hash. A debug or profile build never asks
/// the platform: it registers and enrols with development evidence, which
/// only a non-production environment with the development provider enabled
/// accepts (SEC-008, ADR-0012), so a platform service's outage or throttle
/// cannot stop a development build from registering; a release build never
/// offers it. Such a build gives no per-request evidence either
/// ([PlatformAttestation.integrityToken], [PlatformAttestation.assertion]
/// answer null), so its re-attestation also uses development evidence.
library;

import 'dart:convert';

import 'package:crypto/crypto.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:plux_flutter/src/errors/plux_exception.dart';
import 'package:plux_flutter/src/platform/runtime_channel.dart';
import 'package:plux_flutter/src/security/attestation.dart';

const _channel = RuntimeChannel();

/// The platform's answer when it has no attestation service.
const _unsupported = 'UNSUPPORTED';

/// The error codes of the platform side's contract.
const _platformCodes = {_unsupported, 'PLUX_PLATFORM'};

String _b64url(List<int> bytes) => base64Url.encode(bytes).replaceAll('=', '');

/// Platform attestation through the Android Play Integrity API and iOS App
/// Attest.
///
/// Platform failures become [PluxException]s with
/// [PluxErrorCode.attestationUnavailable] (PLX-6009). Messages and details
/// carry the platform's error code only, and Play Integrity's own integer
/// error code in the details, never evidence, key identifiers or tokens
/// (SEC-092).
final class PlatformAttestation implements Attestation {
  /// Creates the attestation for [appId] in [environment].
  ///
  /// [cloudProjectNumber] is the Google Cloud project Play Integrity runs
  /// under; [buildId] identifies the build in development evidence. [release]
  /// defaults to [kReleaseMode] and [platform] to [defaultTargetPlatform];
  /// tests inject both.
  PlatformAttestation({
    required this.appId,
    required this.environment,
    required this.buildId,
    this.cloudProjectNumber,
    bool? release,
    TargetPlatform? platform,
  }) : _release = release ?? kReleaseMode,
       _platform = platform ?? defaultTargetPlatform;

  /// The app's identifier.
  final String appId;

  /// The environment the device registers in.
  final String environment;

  /// The Google Cloud project number for Play Integrity; null where unset.
  final int? cloudProjectNumber;

  /// Identifies the build in development evidence.
  final String buildId;

  final bool _release;
  final TargetPlatform _platform;

  /// The secret that keeps the App Attest key identifier: a fixed prefix and
  /// the first 16 hex characters of SHA-256 over the app id, a NUL and the
  /// environment, so the name never carries the app's name.
  String get _keyIdName {
    final digest = sha256.convert(utf8.encode('$appId\u0000$environment'));
    final hex = digest.bytes
        .take(8)
        .map((b) => b.toRadixString(16).padLeft(2, '0'))
        .join();
    return 'plux.appattest.$hex';
  }

  @override
  Future<AttestationEvidence> attest({
    required Uint8List challenge,
    required String jkt,
    required String kaJkt,
    required String scaJkt,
    required List<Uint8List> keyAttestationChain,
  }) async {
    // A debug or profile build offers development evidence and asks the
    // platform nothing; the server accepts it only where the development
    // provider is enabled, and production refuses it (SEC-008, build log
    // row 409).
    if (!_release) return DevelopmentEvidence(buildId);
    return _attest(challenge, jkt, kaJkt, scaJkt, keyAttestationChain);
  }

  Future<AttestationEvidence> _attest(
    Uint8List challenge,
    String jkt,
    String kaJkt,
    String scaJkt,
    List<Uint8List> chain,
  ) async {
    final hash = bindingHash(challenge, jkt, kaJkt, scaJkt);
    switch (_platform) {
      case TargetPlatform.android:
        if (chain.isEmpty) {
          throw const PluxException(
            PluxErrorCode.attestationUnavailable,
            'the device key has no key attestation chain',
          );
        }
        final token = await integrityToken(_b64url(hash));
        if (token == null) throw _malformed('integrityToken');
        return AndroidEvidence(
          keyAttestationChain: List.unmodifiable(chain),
          playIntegrityToken: token,
        );
      case TargetPlatform.iOS:
        final keyId = await _call('appAttestKey', const {});
        if (keyId is! Uint8List || keyId.isEmpty) {
          throw _malformed('appAttestKey');
        }
        await _call('secretWrite', {
          'name': _keyIdName,
          'value': _b64url(keyId),
        });
        final object = await _call('appAttestAttest', {
          'keyId': keyId,
          'clientDataHash': hash,
        });
        if (object is! Uint8List || object.isEmpty) {
          throw _malformed('appAttestAttest');
        }
        return IosEvidence(keyId: keyId, attestationObject: object);
      case TargetPlatform.fuchsia ||
          TargetPlatform.linux ||
          TargetPlatform.macOS ||
          TargetPlatform.windows:
        throw const PluxException(
          PluxErrorCode.attestationUnavailable,
          'this platform has no attestation service',
        );
    }
  }

  @override
  Future<AttestationEvidence> scaEnrolment({
    required Uint8List challenge,
    required String jkt,
    required String kaJkt,
    required String scaJkt,
    required List<Uint8List> scaKeyChain,
  }) async {
    // As at registration: a debug or profile build asks the platform nothing
    // (SEC-008).
    if (!_release) return DevelopmentEvidence(buildId);
    switch (_platform) {
      case TargetPlatform.android:
        if (scaKeyChain.isEmpty) {
          throw const PluxException(
            PluxErrorCode.attestationUnavailable,
            'the SCA key has no key attestation chain',
          );
        }
        // The server verifies the SCA key's own chain; the installation
        // was vouched for by the registration's Play Integrity token.
        return AndroidEvidence(
          keyAttestationChain: List.unmodifiable(scaKeyChain),
          playIntegrityToken: '',
        );
      case TargetPlatform.iOS:
        final signed = await assertion(
          bindingHash(challenge, jkt, kaJkt, scaJkt),
        );
        if (signed == null) {
          throw const PluxException(
            PluxErrorCode.attestationUnavailable,
            'the device has no App Attest key to vouch for the SCA key',
          );
        }
        return IosAssertionEvidence(signed);
      case TargetPlatform.fuchsia ||
          TargetPlatform.linux ||
          TargetPlatform.macOS ||
          TargetPlatform.windows:
        throw const PluxException(
          PluxErrorCode.attestationUnavailable,
          'this platform has no attestation service',
        );
    }
  }

  @override
  Future<Uint8List?> assertion(Uint8List clientDataHash) async {
    // A debug or profile build asks the platform nothing (SEC-008): it has
    // no App Attest key, and its re-attestation uses development evidence.
    if (_platform != TargetPlatform.iOS || !_release) return null;
    final stored = await _call('secretRead', {'name': _keyIdName});
    if (stored == null) return null;
    final Uint8List keyId;
    try {
      keyId = base64Url.decode(base64Url.normalize(stored as String));
    } on Object {
      throw _malformed('secretRead');
    }
    final reply = await _call('appAttestAssert', {
      'keyId': keyId,
      'clientDataHash': clientDataHash,
    });
    if (reply is! Uint8List || reply.isEmpty) {
      throw _malformed('appAttestAssert');
    }
    return reply;
  }

  @override
  Future<String?> integrityToken(String requestHash) async {
    // As for assertions: a debug or profile build answers null, so a
    // re-attestation falls back to development evidence instead of failing
    // with PLX-6009 (build log row 409).
    if (_platform != TargetPlatform.android || !_release) return null;
    if (cloudProjectNumber == null) {
      throw const PluxException(
        PluxErrorCode.attestationUnavailable,
        'no Google Cloud project number is configured for Play Integrity',
      );
    }
    final reply = await _call('integrityToken', {
      'requestHash': requestHash,
      'cloudProjectNumber': cloudProjectNumber,
    });
    if (reply is! String || reply.isEmpty) throw _malformed('integrityToken');
    return reply;
  }

  Future<Object?> _call(String method, Map<String, Object?> args) async {
    try {
      return await _channel.invokeMethod<Object?>(method, args);
    } on PlatformException catch (e) {
      throw PluxException(
        PluxErrorCode.attestationUnavailable,
        e.code == _unsupported
            ? 'the platform has no attestation service'
            : 'the platform attestation failed',
        // An unknown code is not echoed: only the contract's codes are.
        // Play Integrity's own error code (StandardIntegrityErrorCode, an
        // integer) is, for diagnosis: the device's status, no evidence and
        // no secret, in the details, which reach developer reports only and
        // never the end user's fallback (build log row 409).
        details: {
          if (_platformCodes.contains(e.code)) 'platformCode': e.code,
          if (e.details case final int code) 'integrityCode': '$code',
          'method': method,
        },
      );
    } on MissingPluginException {
      throw PluxException(
        PluxErrorCode.attestationUnavailable,
        'the platform has no attestation support',
        details: {'method': method},
      );
    }
  }

  PluxException _malformed(String method) => PluxException(
    PluxErrorCode.attestationUnavailable,
    'the platform answered $method with a malformed reply',
    details: {'method': method},
  );
}
