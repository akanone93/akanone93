// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// Has a person confirm a content of codes and values and signs what they
/// have read (SEC-028, ADR-0145).
library;

import 'dart:convert';
import 'dart:typed_data';

import 'package:flutter/widgets.dart';
import 'package:plux_flutter/src/errors/plux_exception.dart';
import 'package:plux_flutter/src/l10n/locale_controller.dart';
import 'package:plux_flutter/src/security/confirmation.dart';
import 'package:plux_flutter/src/security/confirmation_sheet.dart';
import 'package:plux_flutter/src/security/confirmation_words.dart';
import 'package:plux_flutter/src/security/device_keys.dart';
import 'package:plux_flutter/src/security/sca.dart';

/// The two texts from which the phone computes the challenge of an
/// application that checks confirmations itself. The application computes the
/// same challenge from its own copy of them.
final class PluxConfirmationIdentity {
  /// Creates the identity. Neither text may be empty or hold a zero character.
  const PluxConfirmationIdentity({
    required this.purpose,
    required this.application,
  });

  /// What such a signature is for, so that it serves nothing else, such as
  /// `archive.confirmation.v1`.
  final String purpose;

  /// The installation of the application, so that a signature for the one in
  /// test serves none in production.
  final String application;
}

/// A content that an operation asks a person to confirm.
final class ContentRequest {
  /// Creates the request.
  const ContentRequest({
    required this.dataSource,
    required this.operation,
    required this.content,
    required this.spec,
    required this.release,
  });

  /// The data source.
  final String dataSource;

  /// Its operation.
  final String operation;

  /// What the operation's input holds in the place of the content.
  final Object? content;

  /// What the source declares.
  final ConfirmationSpec spec;

  /// The digest of the bundle that declares it.
  final String release;

  @override
  String toString() => 'ContentRequest($dataSource.$operation)';
}

/// What proves that a person confirmed a content.
final class ContentConfirmation {
  /// Creates the proof.
  const ContentConfirmation({
    required this.challengeId,
    required this.challenge,
    required this.content,
    required this.shown,
    required this.signature,
    required this.key,
  });

  /// The server's challenge, empty when the phone computed it.
  final String challengeId;

  /// The 32 bytes of the challenge.
  final Uint8List challenge;

  /// The canonical content.
  final Uint8List content;

  /// The canonical description of what the person has read.
  final Uint8List shown;

  /// ES256 over challenge, content and shown.
  final Uint8List signature;

  /// The thumbprint of the key that signed.
  final String key;

  /// The proof as an application receives it.
  Map<String, Object?> get evidence => {
    'content': utf8.decode(content),
    'shown': utf8.decode(shown),
    'challenge': _base64(challenge),
    'signature': _base64(signature),
    'key': key,
  };

  static String _base64(Uint8List bytes) =>
      base64Url.encode(bytes).replaceAll('=', '');

  @override
  String toString() => 'ContentConfirmation([redacted])';
}

/// Has a person confirm a content.
// Tests and the runtime give different ones.
// ignore: one_member_abstracts
abstract interface class ContentAuthoriser {
  /// Shows the content of [request] and signs it. A refusal throws
  /// [ScaDeclined]; a content that cannot be shown as declared throws
  /// `PLX-6070` and is not signed.
  Future<ContentConfirmation> authoriseContent(ContentRequest request);
}

/// The authoriser of a running app.
final class ScaContentAuthoriser implements ContentAuthoriser {
  /// Creates the authoriser. [limits] gives the most rows and bytes a content
  /// has, [locale] the language on the screen.
  ScaContentAuthoriser({
    required this.challenges,
    required this.keys,
    required this.signer,
    required this.confirmer,
    required this.alias,
    required this.context,
    required this.locale,
    required this.limits,
    this.identity,
    DateTime Function()? clock,
  }) : _clock = clock ?? DateTime.now;

  /// Makes the server's challenges and enrols the key.
  final ChallengeSource challenges;

  /// Holds the key.
  final DeviceKeys keys;

  /// Signs after the person has authenticated.
  final UserAuthSigner signer;

  /// Shows the sheet.
  final ContentConfirmer confirmer;

  /// The alias of the key.
  final String alias;

  /// Where the sheet appears.
  final BuildContext? Function() context;

  /// The language on the screen.
  final PluxLocaleState? Function() locale;

  /// The most rows and bytes of a content.
  final ({int rows, int bytes}) Function() limits;

  /// The texts of the phone's own challenges.
  final PluxConfirmationIdentity? identity;

  final DateTime Function() _clock;
  bool _open = false;

  @override
  Future<ContentConfirmation> authoriseContent(ContentRequest request) async {
    // Two sheets above each other would hide one of the contents.
    if (_open) throw const ScaDeclined();
    _open = true;
    try {
      return await _authorise(request);
    } finally {
      _open = false;
    }
  }

  Future<ContentConfirmation> _authorise(ContentRequest request) async {
    final spec = request.spec;
    final max = limits();
    final text = request.content;
    if (text is! String) {
      throw _mismatch('the operation has no content to confirm');
    }
    final content = ConfirmationContent.parse(
      utf8.encode(text),
      maxRows: max.rows,
      maxBytes: max.bytes,
    );
    _checkEnd(content);
    final language = locale();
    if (language == null) throw _mismatch('no language is loaded');
    final spoken = SpokenConfirmation(content, spec, language);
    final shown = confirmationShown(
      release: request.release,
      language: language.tag,
      title: spoken.title,
      rows: spoken.rows,
    );
    final own = spec.ownChallenge ? _ownChallenge(content) : null;

    final screen = context();
    if (screen == null || !screen.mounted) {
      throw const PluxException(
        PluxErrorCode.deviceKeyUnavailable,
        'there is no screen to show the confirmation on, so it is not signed',
      );
    }
    final key = await _key();
    final issued = own == null
        ? await challenges.challenge(
            dataSource: request.dataSource,
            operation: request.operation,
            summaryJcs: content.bytes,
          )
        : null;
    final challenge = own ?? issued!.bytes;
    // The person would not see what the server wants to add.
    if (challenge.length != 32 || (issued?.displayed.isNotEmpty ?? false)) {
      throw _mismatch('the challenge of the server has another form');
    }
    if (!screen.mounted ||
        !await confirmer.confirmContent(
          screen,
          spoken,
          refuseWatched: spec.refuseWatched,
        )) {
      throw const ScaDeclined();
    }
    _checkEnd(content);
    final Uint8List signature;
    try {
      signature = await signer.signWithUser(
        alias,
        confirmationSignedBytes(
          challenge: challenge,
          content: content.bytes,
          shown: shown,
        ),
        title: language.strings['plux.confirm.confirm'],
        subtitle: spoken.title,
      );
    } on UserAuthenticationCancelled {
      throw const ScaDeclined();
    }
    return ContentConfirmation(
      challengeId: issued?.id ?? '',
      challenge: challenge,
      content: content.bytes,
      shown: shown,
      signature: signature,
      key: key.publicKey.thumbprint,
    );
  }

  Future<DeviceKey> _key() async {
    final key = await keys.load(alias, KeyPurpose.sca);
    if (key != null) return key;
    final made = await challenges.ensureEnrolled()
        ? await keys.load(alias, KeyPurpose.sca)
        : null;
    if (made != null) return made;
    throw const PluxException(
      PluxErrorCode.deviceKeyUnavailable,
      'this device has no strong customer authentication key',
    );
  }

  Uint8List _ownChallenge(ConfirmationContent content) {
    final identity = this.identity;
    // A zero character parts the two texts, so neither may hold one.
    if (identity == null ||
        [
          identity.purpose,
          identity.application,
        ].any((t) => t.isEmpty || t.contains('\u0000'))) {
      throw _mismatch(
        'the source computes its own challenges, and '
        'PluxConfig.confirmationIdentity has no valid texts for them',
      );
    }
    return confirmationChallenge(
      purpose: identity.purpose,
      application: identity.application,
      content: content.bytes,
    );
  }

  void _checkEnd(ConfirmationContent content) {
    if (!_clock().isBefore(content.until)) {
      throw const PluxException(
        PluxErrorCode.scaChallengeInvalid,
        'the time to confirm this content has passed; it is not signed',
      );
    }
  }

  static PluxException _mismatch(String why) =>
      PluxException(PluxErrorCode.scaDynamicLinkingMismatch, why);
}
