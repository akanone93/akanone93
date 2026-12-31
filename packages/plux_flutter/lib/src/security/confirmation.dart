// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// The general form of what a person confirms (SEC-028, ADR-0145): codes and
/// values in one canonical object, the words it needs from the plugin's
/// translations, and the bytes that are signed.
///
/// The form is described in docs/reference/confirmation.md; the vectors in
/// schema/testdata/confirmation are read here and by the server.
library;

import 'dart:convert';
import 'dart:typed_data';

import 'package:crypto/crypto.dart';
import 'package:plux_flutter/src/errors/plux_exception.dart';
import 'package:plux_flutter/src/verify/jcs.dart';

/// The type of a row's value, by which the runtime formats it.
enum ConfirmationType {
  /// A decimal number with all its decimals, a space and a currency code.
  amount(r'^(0|[1-9][0-9]{0,18})(\.[0-9]{1,8})? [A-Z][A-Z0-9]{2,7}$'),

  /// A number or code that a person compares, in parts.
  account(r'^[A-Z0-9•]{1,64}( [A-Z0-9•]{1,64}){0,3}$'),

  /// Another text that is compared as it is.
  text(''),

  /// The name of a person, a shop or a thing.
  name(''),

  /// A count.
  number(r'^(0|[1-9][0-9]{0,18})$'),

  /// A phone number in the form E.164.
  phone(r'^\+[1-9][0-9]{6,14}$'),

  /// A day of the Gregorian calendar.
  date(r'^[0-9]{4}-[0-9]{2}-[0-9]{2}$'),

  /// A moment in UTC with milliseconds.
  instant(
    r'^[0-9]{4}-[0-9]{2}-[0-9]{2}T([01][0-9]|2[0-3]):[0-5][0-9]:[0-5][0-9]\.[0-9]{3}Z$',
  ),

  /// A decimal number in percent.
  percent(r'^(0|[1-9][0-9]{0,8})(\.[0-9]{0,3}[1-9])?$'),

  /// A rhythm, the number of times and the last day, joined by `;`.
  schedule(
    r'^(once;-|(daily|weekly|biweekly|monthly|yearly|any);(-|[1-9][0-9]{0,8}));(-|[0-9]{4}-[0-9]{2}-[0-9]{2})$',
  ),

  /// A code that a translation says in words.
  code(_codeForm);

  const ConfirmationType(this._form);

  final String _form;

  /// Whether [value] is the one form of a value of this type. The form NFC of
  /// a [name] or [text] is not checked here: the runtime has no tables for it,
  /// and whoever checks the confirmation compares the bytes.
  bool accepts(String value) => switch (this) {
    text => _isPlain(value, 140),
    name => _isPlain(value, 200),
    date || instant => _fits(_form, value) && _isDay(value.substring(0, 10)),
    schedule => _fits(_form, value) && _endsOnADay(value),
    _ => _fits(_form, value),
  };
}

const _codeForm = r'^(?=.{1,40}$)[a-z0-9]+(_[a-z0-9]+)*$';
const _referenceForm = r'^[A-Za-z0-9][A-Za-z0-9._:-]{0,127}$';

// 43 letters are 258 bits; the last two belong to nothing and are zero.
const _hashForm = r'^[A-Za-z0-9_-]{42}[AEIMQUYcgkosw048]$';
const _languageForm = r'^(?=.{1,35}$)[a-z]{2,8}(-[A-Za-z0-9]{1,8})*$';

bool _fits(String form, String value) => RegExp(form).hasMatch(value);

bool _endsOnADay(String schedule) {
  final day = schedule.substring(schedule.lastIndexOf(';') + 1);
  return day == '-' || _isDay(day);
}

bool _isDay(String day) {
  final [year, month, date] = [for (final p in day.split('-')) int.parse(p)];
  final t = DateTime.utc(year, month, date);
  return year > 0 && t.year == year && t.month == month && t.day == date;
}

/// One line without spaces at its ends or twice, and without characters that
/// cannot be seen, that change the direction of writing or that begin the
/// text with a mark.
bool _isPlain(String value, int most) =>
    value.isNotEmpty &&
    value.runes.length <= most &&
    !value.startsWith(' ') &&
    !value.endsWith(' ') &&
    !value.contains('  ') &&
    !_hidden.hasMatch(value);

final _hidden = RegExp(
  r'^\p{M}|[^\P{Z} ]|\p{C}|\p{Default_Ignorable_Code_Point}|\u2800',
  unicode: true,
);

/// One fact, in the order in which it is shown.
final class ConfirmationRow {
  /// Creates a row.
  const ConfirmationRow(this.key, this.type, this.value);

  /// The code of the label.
  final String key;

  /// The type of the value.
  final ConfirmationType type;

  /// The value in the one form of its type.
  final String value;

  /// The code in the value that a translation says in words.
  String? get word => switch (type) {
    ConfirmationType.code => value,
    ConfirmationType.schedule => value.substring(0, value.indexOf(';')),
    _ => null,
  };

  @override
  String toString() => 'ConfirmationRow([redacted])';
}

/// What a person confirms. It exists only in its right form.
final class ConfirmationContent {
  const ConfirmationContent._(
    this.act,
    this.rows,
    this.reference,
    this.until,
    this.bytes,
  );

  /// Reads the canonical bytes of a content and refuses every other form of
  /// the same facts, with [PluxErrorCode.scaDynamicLinkingMismatch].
  factory ConfirmationContent.parse(
    Uint8List bytes, {
    required int maxRows,
    required int maxBytes,
  }) {
    final content = bytes.length > maxBytes ? null : _read(bytes, maxRows);
    if (content != null) return content;
    throw const PluxException(
      PluxErrorCode.scaDynamicLinkingMismatch,
      'what is to be confirmed does not have the form of a confirmation; it '
      'is neither shown nor signed',
    );
  }

  static ConfirmationContent? _read(Uint8List bytes, int maxRows) {
    if (!isCanonicalJson(bytes)) return null;
    final json = jsonDecode(utf8.decode(bytes));
    if (json is! Map<String, Object?>) return null;
    bool fits(String member, String form, {bool needed = true}) {
      final v = json[member];
      return v == null
          ? !needed && !json.containsKey(member)
          : v is String && _fits(form, v);
    }

    final list = json['rows'];
    final until = json['until'];
    if (json['v'] != '1' ||
        json.keys.any((k) => !_members.contains(k)) ||
        !fits('act', _codeForm) ||
        !fits('ref', _referenceForm) ||
        !fits('for', _referenceForm, needed: false) ||
        !fits('hash', _hashForm, needed: false) ||
        until is! String ||
        !ConfirmationType.instant.accepts(until) ||
        list is! List<Object?> ||
        list.length > maxRows) {
      return null;
    }
    final rows = <ConfirmationRow>[];
    for (final item in list) {
      final row = _readRow(item);
      if (row == null || rows.any((r) => r.key == row.key)) return null;
      rows.add(row);
    }
    return ConfirmationContent._(
      json['act']! as String,
      List.unmodifiable(rows),
      json['ref']! as String,
      DateTime.parse(until),
      bytes,
    );
  }

  static ConfirmationRow? _readRow(Object? item) {
    if (item is! Map<String, Object?> || item.length != 3) return null;
    final key = item['key'];
    final type = ConfirmationType.values.asNameMap()[item['type']];
    final value = item['value'];
    if (key is! String || type == null || value is! String) return null;
    return _fits(_codeForm, key) && type.accepts(value)
        ? ConfirmationRow(key, type, value)
        : null;
  }

  static const _members = {'v', 'act', 'rows', 'ref', 'for', 'hash', 'until'};

  /// The code of what happens.
  final String act;

  /// The facts, all of which are shown.
  final List<ConfirmationRow> rows;

  /// What the confirmation belongs to.
  final String reference;

  /// The moment after which the confirmation is void.
  final DateTime until;

  /// The exact bytes, which are what is signed.
  final Uint8List bytes;

  /// The keys of the translations that this content needs.
  List<String> get words => [
    confirmationTitleKey(act),
    for (final row in rows) ...[
      confirmationLabelKey(row.key),
      if (row.word case final word?) confirmationWordKey(row.key, word),
    ],
  ];

  @override
  String toString() => 'ConfirmationContent([redacted])';
}

// A translation key has no underscore, so each is written as a hyphen; a code
// has no hyphen, so two codes never share a key.
String _wordKey(String codes) => 'confirm.${codes.replaceAll('_', '-')}';

/// The translation key of the title of [act].
String confirmationTitleKey(String act) => _wordKey(act);

/// The translation key of the label of a row.
String confirmationLabelKey(String key) => _wordKey(key);

/// The translation key of the word for [code] in the row [key].
String confirmationWordKey(String key, String code) => _wordKey('$key.$code');

/// The canonical bytes of what a person has seen: the digest of the plugin's
/// [release], the [language], and the hash of the title and of every row's
/// label and value as they stood on the screen.
Uint8List confirmationShown({
  required String release,
  required String language,
  required String title,
  required List<(String label, String value)> rows,
}) {
  if (!_fits(_referenceForm, release) || !_fits(_languageForm, language)) {
    throw const PluxException(
      PluxErrorCode.scaDynamicLinkingMismatch,
      'the release or the language that is shown has no valid name; nothing '
      'is signed',
    );
  }
  final lines = [
    title,
    for (final (label, value) in rows) ...[label, value],
  ];
  return utf8.encode(
    canonicalJson({
      'release': release,
      'language': language,
      'lines': _hash(utf8.encode(lines.join('\n'))),
    }),
  );
}

/// The challenge of an operation whose application checks the confirmation
/// itself. [purpose] and [application] stand in the configuration of the app.
Uint8List confirmationChallenge({
  required String purpose,
  required String application,
  required Uint8List content,
}) => _sha256([
  ...utf8.encode(purpose),
  0,
  ...utf8.encode(application),
  0,
  ...content,
]);

/// The 96 bytes the key of the phone signs: the challenge, the hash of the
/// content and the hash of what was shown.
Uint8List confirmationSignedBytes({
  required Uint8List challenge,
  required Uint8List content,
  required Uint8List shown,
}) {
  if (challenge.length != 32) {
    throw const PluxException(
      PluxErrorCode.scaDynamicLinkingMismatch,
      'the challenge does not have 32 bytes; nothing is signed',
    );
  }
  return Uint8List.fromList([
    ...challenge,
    ..._sha256(content),
    ..._sha256(shown),
  ]);
}

/// The hash of the signed bytes, to which a sealed secret is bound.
String confirmationSignedHash(Uint8List signed) => _hash(signed);

Uint8List _sha256(List<int> bytes) =>
    Uint8List.fromList(sha256.convert(bytes).bytes);

String _hash(List<int> bytes) =>
    base64Url.encode(_sha256(bytes)).replaceAll('=', '');
