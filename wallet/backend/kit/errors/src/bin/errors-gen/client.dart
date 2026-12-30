// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

// The fixed part of the client; errors-gen writes the codes below it.

/// What the caller of a failed operation has to do.
sealed class WalletRetry {
  const WalletRetry();

  static WalletRetry? _read(Map<String, Object?> fields) {
    final hasAfter = fields.containsKey('retry_after');
    final hasMovement = fields.containsKey('movement_id');
    final hasRecord = fields.containsKey('record_id');
    final after = fields['retry_after'];
    final movement = fields['movement_id'];
    final record = fields['record_id'];
    return switch ((fields['retry'], hasAfter, hasMovement, hasRecord)) {
      ('no', false, false, false) => const WalletRetryNo(),
      ('new_intention', false, false, false) => const WalletRetryNewIntention(),
      ('after', true, false, false) when after is int && _isCount(after) =>
        WalletRetryAfter(Duration(seconds: after)),
      ('read_state', false, true, false)
          when movement is String && _movementId.hasMatch(movement) =>
        WalletRetryReadState(movement),
      ('read_state', false, false, true)
          when record is String && _recordId.hasMatch(record) =>
        WalletRetryReadRecord(record),
      _ => null,
    };
  }

  Map<String, Object> _toJson();
}

/// Do not repeat.
final class WalletRetryNo extends WalletRetry {
  const WalletRetryNo();

  @override
  Map<String, Object> _toJson() => {'retry': 'no'};
}

/// The same request may be repeated after this time, a number of whole seconds.
final class WalletRetryAfter extends WalletRetry {
  const WalletRetryAfter(this.after);

  final Duration after;

  @override
  Map<String, Object> _toJson() => {
    'retry': 'after',
    'retry_after': after.inSeconds,
  };
}

/// A repeat needs a new idempotency key.
final class WalletRetryNewIntention extends WalletRetry {
  const WalletRetryNewIntention();

  @override
  Map<String, Object> _toJson() => {'retry': 'new_intention'};
}

/// Money may have moved: read the state of this movement and do not repeat.
final class WalletRetryReadState extends WalletRetry {
  const WalletRetryReadState(this.movementId);

  final String movementId;

  @override
  Map<String, Object> _toJson() => {
    'retry': 'read_state',
    'movement_id': movementId,
  };
}

/// An effect may have happened outside: read this record and do not repeat.
final class WalletRetryReadRecord extends WalletRetry {
  const WalletRetryReadRecord(this.recordId);

  final String recordId;

  @override
  Map<String, Object> _toJson() => {
    'retry': 'read_state',
    'record_id': recordId,
  };
}

/// A value for the text of an error.
sealed class WalletErrorValue {
  const WalletErrorValue();

  static WalletErrorValue? _read(Object? value) => switch (value) {
    final int count when _isCount(count) => WalletErrorCount(count),
    final String text => WalletErrorText(text),
    final List<Object?> names when names.length <= 20 && names.every(_isName) =>
      WalletErrorNames(List.unmodifiable(names.cast<String>())),
    {'currency_code': final String currency, 'minor_units': final String units}
        when value.length == 2 &&
            _currency.hasMatch(currency) &&
            _wholeNumber.hasMatch(units) &&
            BigInt.parse(units).toSigned(64) == BigInt.parse(units) =>
      WalletErrorAmount(currency, BigInt.parse(units)),
    _ => null,
  };

  Object _toJson();
}

/// A count, such as the attempts left.
final class WalletErrorCount extends WalletErrorValue {
  const WalletErrorCount(this.count);

  final int count;

  @override
  Object _toJson() => count;
}

/// An amount in smallest units of its currency.
final class WalletErrorAmount extends WalletErrorValue {
  const WalletErrorAmount(this.currencyCode, this.minorUnits);

  final String currencyCode;
  final BigInt minorUnits;

  @override
  Object _toJson() => {
    'currency_code': currencyCode,
    'minor_units': minorUnits.toString(),
  };
}

/// An instant in UTC or the name of a field.
final class WalletErrorText extends WalletErrorValue {
  const WalletErrorText(this.text);

  final String text;

  @override
  Object _toJson() => text;
}

/// Several names, such as the fields that are missing.
final class WalletErrorNames extends WalletErrorValue {
  const WalletErrorNames(this.names);

  final List<String> names;

  @override
  Object _toJson() => names;
}

final RegExp _code = RegExp(r'^WLT-[0-9]{4}$');
final RegExp _currency = RegExp(r'^[A-Z]{3}$');
final RegExp _movementId = RegExp(r'^mov_[0-7][0-9a-hjkmnp-tv-z]{25}$');
final RegExp _recordId = RegExp(
  r'^(?!mov_)[a-z]{3}_[0-7][0-9a-hjkmnp-tv-z]{25}$',
);
final RegExp _wholeNumber = RegExp(r'^(0|-?[1-9][0-9]{0,18})$');

final RegExp _name = RegExp(r'^[a-z][a-z0-9_.]{0,49}$');

bool _isName(Object? name) => name is String && _name.hasMatch(name);

bool _isCount(int value) => value >= 0 && value <= 4294967295;

/// A failure as a program answers it. The text for the person is the app's own translation under
/// [messageKey].
final class WalletError {
  const WalletError({
    required this.code,
    required this.codeText,
    required this.reason,
    required this.messageKey,
    required this.messageArgs,
    required this.retry,
    required this.nextStep,
    required this.traceId,
  });

  /// Null for a code that this release does not know.
  final WalletErrorCode? code;

  /// The code as it was received.
  final String codeText;
  final String reason;
  final String messageKey;
  final Map<String, WalletErrorValue> messageArgs;
  final WalletRetry retry;
  final String? nextStep;
  final String traceId;

  /// Reads a decoded answer. Fields that this release does not know are left out. Returns null if
  /// a known field is missing or malformed or if the advice does not fit its field; then the
  /// outcome is unknown.
  static WalletError? read(Object? answer) {
    if (answer is! Map<String, Object?>) return null;
    final retry = WalletRetry._read(answer);
    final args = answer['message_args'];
    if (retry == null || args is! Map<String, Object?>) return null;
    final values = <String, WalletErrorValue>{};
    for (final MapEntry(:key, :value) in args.entries) {
      final read = WalletErrorValue._read(value);
      if (read == null) return null;
      values[key] = read;
    }
    if (answer
        case {
          'code': final String code,
          'reason': final String reason,
          'message_key': final String messageKey,
          'trace_id': final String traceId,
        }
        when _code.hasMatch(code)) {
      final nextStep = answer['next_step'];
      final hasNextStep = answer.containsKey('next_step');
      if (hasNextStep != nextStep is String) return null;
      return WalletError(
        code: WalletErrorCode.of(code),
        codeText: code,
        reason: reason,
        messageKey: messageKey,
        messageArgs: values,
        retry: retry,
        nextStep: nextStep as String?,
        traceId: traceId,
      );
    }
    return null;
  }

  /// The answer as it stands on the wire.
  Map<String, Object> toJson() => {
    'code': codeText,
    'reason': reason,
    'message_key': messageKey,
    'message_args': {
      for (final MapEntry(:key, :value) in messageArgs.entries)
        key: value._toJson(),
    },
    ...retry._toJson(),
    'next_step': ?nextStep,
    'trace_id': traceId,
  };
}
