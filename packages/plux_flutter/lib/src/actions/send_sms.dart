// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// The `sendSms` action (CHN-027): a declared SMS template goes through
/// `MessagingService.SendSms`. The device names the template and its
/// parameters, never a text; the server checks consent, the limits and the
/// number again. No number, parameter or text reaches a message, a trace or
/// an event (SCH-012, SEC-092).
library;

import 'dart:convert';
import 'dart:typed_data';

import 'package:plux_flutter/src/actions/action_error.dart';
import 'package:plux_flutter/src/actions/handlers.dart';
import 'package:plux_flutter/src/data/client.dart' show AuthSession;
import 'package:plux_flutter/src/data/failure.dart';
import 'package:plux_flutter/src/errors/plux_exception.dart';
import 'package:plux_flutter/src/pxl/types.dart';

/// The messaging capabilities a plugin declares (SEC-080).
const String smsCapability = 'sms';

/// The capability to send to a number other than the person's own.
const String smsAnyRecipientCapability = 'sms.anyRecipient';

/// A parameter a template declares.
final class SmsParam {
  /// Creates the parameter.
  const SmsParam(
    this.name,
    this.type, {
    this.required = false,
    this.sensitive = false,
  });

  /// Its name.
  final String name;

  /// Its declared type.
  final PxlType type;

  /// Whether it must be given.
  final bool required;

  /// Whether it is tagged `sensitive` (SCH-012).
  final bool sensitive;
}

/// What the active release says about sending one template of a plugin.
final class SmsTarget {
  /// Creates the target.
  const SmsTarget({
    required this.pluginVersion,
    required this.messaging,
    required this.params,
  });

  /// The version of the plugin the device runs.
  final int pluginVersion;

  /// The plugin's messaging capabilities.
  final List<String> messaging;

  /// The template's parameters, or null when the plugin has no such template.
  final List<SmsParam>? params;
}

/// Calls `MessagingService.SendSms` over the device's DPoP-bound channel.
/// Failures are [DataFailure]s, as the gateway's are.
abstract interface class SmsServer {
  /// Sends [template] of [plugin]; calls with the same [idempotencyKey] send
  /// one message (SRV-005). The host's [userToken] is exchanged for the
  /// audience `plux:messaging`; [to] is empty for the person's own number.
  Future<void> sendSms({
    required String plugin,
    required int pluginVersion,
    required String template,
    required Uint8List params,
    required String to,
    required String locale,
    required String idempotencyKey,
    String? userToken,
  });
}

/// What `sendSms` needs from the runtime; installed as a step service.
final class SmsRuntime {
  /// Creates the runtime services.
  SmsRuntime({
    required this.resolve,
    required this.locale,
    this.server,
    this.auth,
  });

  /// The template [template] of [plugin] in the active release, or null when
  /// no release is active. Throws `PluxException` when it cannot be read.
  final SmsTarget? Function(String plugin, String template) resolve;

  /// The language the device shows (BCP 47).
  final String Function() locale;

  /// The server channel, or null where no runtime provides one.
  final SmsServer? server;

  /// The host's auth delegate, which supplies the end-user token.
  final AuthSession? auth;
}

/// The handlers of the messaging actions, by action name.
final Map<String, ActionHandler> messagingHandlers = {
  'sendSms': actionHandler(_sendSms),
};

/// A number in E.164 form, as the server accepts it.
final RegExp _e164 = RegExp(r'^\+[1-9][0-9]{6,14}$');

ActionError _refused(String why) => ActionError(
  ActionErrorKind.permission,
  PluxErrorCode.smsNotAllowed,
  'sendSms: $why',
);

Future<StepResult> _sendSms(StepContext c, Map<String, Object?> i) async {
  final rt = c.service<SmsRuntime>();
  final server = rt?.server;
  if (rt == null || server == null) {
    throw const ActionError(
      ActionErrorKind.custom,
      PluxErrorCode.actionsNotAvailable,
      'sendSms: this runtime cannot reach the server',
    );
  }
  final template = i['template'];
  if (template is! String || template.isEmpty) {
    throw const ActionError.validation(
      'sendSms: template is not a non-empty string',
    );
  }
  final SmsTarget? target;
  try {
    target = rt.resolve(c.pluginKey, template);
  } on PluxException catch (e) {
    throw ActionError(ActionErrorKind.custom, e.code, 'sendSms: $template');
  }
  if (target == null || !target.messaging.contains(smsCapability)) {
    throw _refused('the plugin does not have the capability $smsCapability');
  }
  // An SMS is stored in clear by operators and phones (SCH-012).
  if (c.sensitiveInputs.contains('params')) {
    throw _refused('a sensitive value is not sent by SMS');
  }
  final to = i['to'];
  if (to != null) {
    if (to is! String || !_e164.hasMatch(to)) {
      throw const ActionError.validation(
        'sendSms: to is not a number in E.164 form',
      );
    }
    if (!target.messaging.contains(smsAnyRecipientCapability)) {
      throw _refused(
        'the plugin does not have the capability $smsAnyRecipientCapability',
      );
    }
  }
  final declared = target.params;
  if (declared == null) {
    throw ActionError.validation(
      'sendSms: the plugin has no template $template',
    );
  }
  if (declared.any((p) => p.sensitive)) {
    throw _refused('a sensitive parameter is not sent by SMS');
  }
  final params = _params(template, declared, i['params']);
  // One key per execution of the step, reused by its retries.
  final key = c.execution?.key ?? c.clock.uuid();
  var user = await rt.auth?.token();
  var refreshed = false;
  while (true) {
    try {
      await server.sendSms(
        plugin: c.pluginKey,
        pluginVersion: target.pluginVersion,
        template: template,
        params: params,
        to: to is String ? to : '',
        locale: rt.locale(),
        idempotencyKey: key,
        userToken: user,
      );
      return const StepDone();
    } on DataFailure catch (f) {
      // A rejected host token is refreshed once and the call repeated with
      // the same key, so one message is sent.
      if (user != null &&
          !refreshed &&
          f.code == PluxErrorCode.userTokenInvalid) {
        refreshed = true;
        user = await rt.auth?.refresh();
        if (user != null) continue;
      }
      throw f.toActionError();
    }
  }
}

/// The parameters as JSON, each checked against its declaration. No failure
/// names a value.
Uint8List _params(String template, List<SmsParam> declared, Object? given) {
  final ActionError unfit = ActionError.validation(
    'sendSms: the parameters do not fit template $template',
  );
  final values = given ?? const <String, Object?>{};
  if (values is! Map<Object?, Object?> ||
      values.keys.any((k) => !declared.any((p) => p.name == k))) {
    throw unfit;
  }
  final out = <String, Object?>{};
  for (final p in declared) {
    final v = values[p.name];
    if (v == null) {
      if (p.required) throw unfit;
      continue;
    }
    try {
      out[p.name] = toJson(fromJson(p.type, toJson(v)));
    } on FormatException {
      throw unfit;
    }
  }
  return Uint8List.fromList(utf8.encode(jsonEncode(out)));
}
