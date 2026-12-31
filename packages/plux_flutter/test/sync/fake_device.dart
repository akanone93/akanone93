// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// Stand-ins for the platform's device keys and attestation, for tests of
/// the registration and token flow: no platform channel, deterministic
/// keys, and a record of what the flow asked of them.
library;

import 'dart:typed_data';

import 'package:http/http.dart' as http;
import 'package:plux_flutter/src/errors/plux_exception.dart';
import 'package:plux_flutter/src/security/attestation.dart';
import 'package:plux_flutter/src/security/device_keys.dart';
import 'package:plux_flutter/src/security/dpop.dart';
import 'package:plux_flutter/src/sync/api_client.dart';
import 'package:plux_flutter/src/sync/device_auth.dart';
import 'package:plux_flutter/src/sync/object_access.dart';
import 'package:plux_flutter/src/sync/sync_engine.dart';

/// [DeviceKeys] in memory; every created key is new and distinct.
final class FakeDeviceKeys implements DeviceKeys {
  /// The keys by alias.
  final Map<String, DeviceKey> stored = {};

  /// The challenge of each `create`, in order.
  final List<Uint8List?> challenges = [];

  /// The challenge of each key-agreement `create`, in order.
  final List<Uint8List?> agreementChallenges = [];

  /// The aliases deleted, in order.
  final List<String> deleted = [];

  /// The aliases signed with, in order.
  final List<String> signed = [];

  /// The chain a key created with a challenge reports.
  List<Uint8List> chain = [];

  /// Where created keys live.
  KeyStorage storage = KeyStorage.tee;

  var _created = 0;
  var _agreements = 0;

  /// The number of keys created, key-agreement keys apart.
  int get created => _created;

  @override
  Future<DeviceKey> create(
    String alias,
    KeyPurpose purpose, {
    Uint8List? challenge,
    bool strongBox = true,
  }) async {
    // Key-agreement keys are counted apart, so the tests of the DPoP flow
    // keep counting the keys they care about.
    final n = purpose == KeyPurpose.agreement
        ? (200 + ++_agreements) % 256
        : ++_created;
    (purpose == KeyPurpose.agreement ? agreementChallenges : challenges).add(
      challenge,
    );
    final key = DeviceKey(
      alias: alias,
      purpose: purpose,
      publicKey: EcPublicKey(
        Uint8List.fromList(List.filled(32, n)),
        Uint8List.fromList(List.filled(32, n % 100 + 100)),
      ),
      storage: storage,
    );
    stored[alias] = key;
    return DeviceKey(
      alias: alias,
      purpose: purpose,
      publicKey: key.publicKey,
      storage: storage,
      attestationChain: challenge == null ? const [] : chain,
    );
  }

  @override
  Future<DeviceKey?> load(String alias, KeyPurpose purpose) async =>
      stored[alias];

  @override
  Future<Uint8List> sign(String alias, Uint8List data) async {
    signed.add(alias);
    return Uint8List.fromList([for (var i = 0; i < 64; i++) i]);
  }

  @override
  Future<Uint8List> agree(String alias, EcPublicKey peer) async =>
      throw UnimplementedError('FakeDeviceKeys.agree');

  @override
  Future<void> delete(String alias) async {
    deleted.add(alias);
    stored.remove(alias);
  }
}

/// The credentials [keys] give this isolate for the stored objects of the
/// server at [endpoint], through [client] (DEP-041).
DeviceObjectAccess fakeObjectAccess(
  http.Client client,
  Uri endpoint, {
  required DeviceKeys keys,
}) {
  final api = PluxApiClient(client, endpoint);
  return DeviceObjectAccess(
    api: api,
    auth: DeviceAuth(
      api: api,
      keys: keys,
      attestation: FakeAttestation(),
      credentials: MemoryCredentialStore(),
      appId: 'app_fake',
      environment: 'production',
      device: const DeviceInfo(
        platform: 'android',
        osVersion: '14',
        runtimeVersion: '0.1.0',
        hostBuild: '1',
      ),
    ),
  );
}

/// [Attestation] with canned answers that records its calls.
final class FakeAttestation implements Attestation {
  /// Creates the fake; [evidence] is what `attest` returns.
  FakeAttestation({
    this.evidence = const DevelopmentEvidence('build-1'),
    this.assertionBytes,
    this.token,
    this.scaEvidence = const DevelopmentEvidence('build-1'),
  });

  /// What `scaEnrolment` returns.
  AttestationEvidence scaEvidence;

  /// The arguments of each `scaEnrolment`, in order.
  final List<
    ({
      Uint8List challenge,
      String jkt,
      String kaJkt,
      String scaJkt,
      String requestJkt,
      List<Uint8List> chain,
    })
  >
  enrolments = [];

  /// What `attest` returns.
  AttestationEvidence evidence;

  /// When set, `attest` throws it.
  PluxException? failure;

  /// What `assertion` returns.
  Uint8List? assertionBytes;

  /// What `integrityToken` returns.
  String? token;

  /// The arguments of each `attest`, in order.
  final List<
    ({
      Uint8List challenge,
      String jkt,
      String kaJkt,
      String scaJkt,
      String requestJkt,
      List<Uint8List> chain,
    })
  >
  attested = [];

  /// The client data hash of each `assertion`, in order.
  final List<Uint8List> assertedHashes = [];

  /// The request hash of each `integrityToken`, in order.
  final List<String> integrityHashes = [];

  @override
  Future<AttestationEvidence> attest({
    required Uint8List challenge,
    required String jkt,
    required String kaJkt,
    required String scaJkt,
    required List<Uint8List> keyAttestationChain,
    String requestJkt = '',
  }) async {
    final f = failure;
    if (f != null) throw f;
    attested.add((
      challenge: challenge,
      jkt: jkt,
      kaJkt: kaJkt,
      scaJkt: scaJkt,
      requestJkt: requestJkt,
      chain: keyAttestationChain,
    ));
    return evidence;
  }

  @override
  Future<AttestationEvidence> scaEnrolment({
    required Uint8List challenge,
    required String jkt,
    required String kaJkt,
    required String scaJkt,
    required List<Uint8List> scaKeyChain,
    String requestJkt = '',
  }) async {
    enrolments.add((
      challenge: challenge,
      jkt: jkt,
      kaJkt: kaJkt,
      scaJkt: scaJkt,
      requestJkt: requestJkt,
      chain: scaKeyChain,
    ));
    return scaEvidence;
  }

  @override
  Future<Uint8List?> assertion(Uint8List clientDataHash) async {
    assertedHashes.add(clientDataHash);
    return assertionBytes;
  }

  @override
  Future<String?> integrityToken(String requestHash) async {
    integrityHashes.add(requestHash);
    return token;
  }
}

/// A device token [value] that expires far ahead, with proofs signed by a
/// [FakeDeviceKeys] key.
DeviceToken fakeToken(String value) => DeviceToken(
  value,
  DateTime.utc(2100),
  DpopProofs(
    keys: FakeDeviceKeys(),
    alias: 'alias',
    publicKey: EcPublicKey(Uint8List(32), Uint8List(32)),
  ),
);
