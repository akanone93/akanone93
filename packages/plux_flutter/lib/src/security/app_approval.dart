// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// The approval in this app of what its user started on a text channel, such
/// as a transfer over USSD (USSD-028): the runtime asks the server for the
/// action that waits, shows it on the confirmation sheet of every other
/// transaction, and signs it with the device's SCA key. The action itself is
/// done by the text channel, when the user dials again.
///
/// Only the server decides that an action is approved. It lets a device see
/// and answer an action only with a user token the host's own token was
/// exchanged for, so the runtime never says who the user is.
library;

import 'dart:async';
import 'dart:developer' as developer;
import 'dart:typed_data';

import 'package:plux_flutter/src/errors/plux_exception.dart';
import 'package:plux_flutter/src/security/device_keys.dart';
import 'package:plux_flutter/src/security/sca.dart';

/// The value of the `plux` key in the data of the notification that says that
/// something waits (`push.ApprovalMarker` on the server).
const String approvalPushMarker = 'approval';

/// Whether [payload] is the data of that notification for the app [appId]. It
/// names nothing of the action.
bool isApprovalPush(Map<String, Object?> payload, String appId) {
  if (payload['plux'] != approvalPushMarker) return false;
  final app = payload['app'];
  return app == null || app == appId;
}

/// An action that waits for the user.
final class AppApproval {
  /// Creates the action.
  const AppApproval({
    required this.id,
    required this.challenge,
    required this.summaryJcs,
  });

  /// What the answer names it by.
  final String id;

  /// The random bytes the SCA key signs together with the summary.
  final Uint8List challenge;

  /// The canonical summary the user was shown on the text channel.
  final Uint8List summaryJcs;

  @override
  String toString() => 'AppApproval([redacted])';
}

/// Asks the Plux server for approvals: the sync isolate holds the device's
/// token and DPoP key, so the requests are made there (L-6).
abstract interface class AppApprovals {
  /// The action that waits for the user of the host's [userToken], or null
  /// (`ScaService.GetAppApproval`).
  Future<AppApproval?> waitingApproval(String userToken);

  /// Answers the action [id] for the same user: approves it with the SCA key's
  /// [signature], and declines it without one
  /// (`ScaService.AnswerAppApproval`).
  Future<void> answerApproval(
    String userToken,
    String id, {
    Uint8List? signature,
  });

  /// Makes the server forget who is signed in on this device
  /// (`ScaService.EndAppApprovals`).
  Future<void> endApprovals();
}

/// Shows the user what waits for them and sends their answer.
final class AppApprovalPrompt {
  /// Creates the prompt. [sca] gives the sheet, the SCA key and the screen;
  /// [userToken] is the host's token of its user, null when nobody is signed
  /// in; [report] is told what went wrong.
  AppApprovalPrompt({
    required this.approvals,
    required this.sca,
    required this.userToken,
    required this.report,
  });

  /// Where the actions come from and the answers go.
  final AppApprovals approvals;

  /// The device side of strong customer authentication.
  final ScaService sca;

  /// The host's token of its user, or null.
  final Future<String?> Function() userToken;

  /// Receives a failure.
  final void Function(PluxException error) report;

  Future<void>? _running;
  var _again = false;
  var _session = 0;
  var _known = false;
  var _endOwed = false;
  final Set<PluxErrorCode> _reported = {};

  /// Asks for the action that waits and has the user answer it. Never throws.
  ///
  /// One check runs at a time; one asked for meanwhile follows it, since it may
  /// be about a newer action.
  Future<void> check() {
    _again = true;
    return _running ??= _drain().whenComplete(() => _running = null);
  }

  Future<void> _drain() async {
    while (_again) {
      _again = false;
      try {
        await _check();
        _reported.clear();
      } on PluxException catch (e) {
        _failed(e);
      } on Object catch (e) {
        developer.log('approval check failed: ${e.runtimeType}', name: 'plux');
      }
    }
  }

  /// Reports [e] once until a check succeeds, because a device that may not
  /// approve is told so at every one. That there is no connection is nothing to
  /// report: the action is found at the next check.
  void _failed(PluxException e) {
    if (e.code == PluxErrorCode.dataNetworkFailed) {
      developer.log('approval check failed: ${e.code}', name: 'plux');
    } else if (_reported.add(e.code)) {
      report(e);
    }
  }

  Future<void> _check() async {
    final session = _session;
    final user = await userToken();
    // A host may sign its user out without telling Plux to log out.
    if (_endOwed || (user == null && _known)) await _end();
    if (user == null || !await _hasKey()) return;
    _known = true;
    final waiting = await approvals.waitingApproval(user);
    if (waiting == null || session != _session) return;
    final summary = TransactionSummary.tryParse(waiting.summaryJcs);
    if (summary == null || summary.payee == null) {
      throw const PluxException(
        PluxErrorCode.scaDynamicLinkingMismatch,
        'the action that waits has a summary the user cannot be shown in full; '
        'it is not signed',
      );
    }
    final screen = sca.context();
    if (screen == null || !screen.mounted) {
      throw const PluxException(
        PluxErrorCode.deviceKeyUnavailable,
        'there is no screen to show the action that waits on, so it is not '
        'signed',
      );
    }
    final confirmed = await sca.confirmer.confirm(screen, summary);
    // Who signed out while the sheet was open answers nothing any more.
    if (session != _session) return;
    final signature = confirmed ? await _sign(waiting, summary) : null;
    if (session != _session) return;
    await approvals.answerApproval(user, waiting.id, signature: signature);
  }

  /// Whether the device has an SCA key. Without one the server shows it nothing,
  /// and a check is no reason to make one.
  Future<bool> _hasKey() async {
    try {
      return await sca.keys.load(sca.alias, KeyPurpose.sca) != null;
    } on PluxException catch (e) {
      if (e.code != PluxErrorCode.deviceKeyUnavailable) rethrow;
      return false;
    }
  }

  /// The signature, or null when the user cancels the system prompt, which
  /// declines the action as it does any transaction.
  Future<Uint8List?> _sign(
    AppApproval waiting,
    TransactionSummary summary,
  ) async {
    try {
      return await sca.signer.signWithUser(
        sca.alias,
        scaSigningInput(waiting.challenge, waiting.summaryJcs),
        title: scaPromptTitle,
        subtitle: '${summary.amount} ${summary.currency} to ${summary.payee}',
      );
    } on UserAuthenticationCancelled {
      return null;
    }
  }

  /// The user signed out: what is on the sheet is not answered any more, and the
  /// server forgets who was signed in. Without a connection it is told before
  /// the next check. Never throws.
  Future<void> signedOut() async {
    _session++;
    try {
      await _end();
    } on Object catch (e) {
      developer.log('ending approvals failed: ${e.runtimeType}', name: 'plux');
    }
  }

  Future<void> _end() async {
    _endOwed = true;
    await approvals.endApprovals();
    _endOwed = _known = false;
  }
}
