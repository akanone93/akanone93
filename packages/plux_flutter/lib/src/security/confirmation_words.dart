// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// What a plugin declares that a person may confirm (SEC-028, ADR-0145), and
/// how a content is said with it: the words come from the declaration, every
/// value is formatted here by its type.
library;

import 'package:plux_flutter/src/errors/plux_exception.dart';
import 'package:plux_flutter/src/l10n/calendar/calendar.dart';
import 'package:plux_flutter/src/l10n/l10n.dart';
import 'package:plux_flutter/src/l10n/locale_controller.dart';
import 'package:plux_flutter/src/security/confirmation.dart';

/// A word in every language of the release, by language tag.
typedef ConfirmationWord = Map<String, String>;

/// A fact that a content of an act may hold.
final class ConfirmationRowSpec {
  /// Creates the declaration of a row.
  const ConfirmationRowSpec(this.type, this.label, [this.words = const {}]);

  /// The type its value has.
  final ConfirmationType type;

  /// Its label.
  final ConfirmationWord label;

  /// The words of the codes its value may have.
  final Map<String, ConfirmationWord> words;
}

/// What may be confirmed: its title and its rows by key.
typedef ConfirmationActSpec = ({
  ConfirmationWord title,
  Map<String, ConfirmationRowSpec> rows,
});

/// The general confirmation a data source asks for.
final class ConfirmationSpec {
  /// Creates the declaration.
  const ConfirmationSpec({
    required this.content,
    required this.acts,
    this.evidence,
    this.ownChallenge = false,
    this.byApplication = false,
    this.refuseWatched = false,
  });

  /// Reads the declaration the compiler wrote. A member of another form
  /// throws, so that the source is unusable rather than unconfirmed.
  factory ConfirmationSpec.read(Map<String, Object?> json) {
    ConfirmationWord word(Object? v) => (v! as Map<String, Object?>).cast();
    Map<String, Object?> map(Object? v) => v! as Map<String, Object?>;
    bool isApplication(String member) => switch (json[member]) {
      null || 'platform' => false,
      'application' => true,
      _ => throw FormatException('confirmation.$member'),
    };
    return ConfirmationSpec(
      content: json['content']! as String,
      evidence: json['evidence'] as String?,
      ownChallenge: isApplication('challenge'),
      byApplication: isApplication('verify'),
      refuseWatched: switch (json['obscured']) {
        null || 'warn' => false,
        'refuse' => true,
        _ => throw const FormatException('confirmation.obscured'),
      },
      acts: {
        for (final act in map(json['acts']).entries)
          act.key: (
            title: word(map(act.value)['title']),
            rows: {
              for (final row in map(map(act.value)['rows']).entries)
                row.key: ConfirmationRowSpec(
                  ConfirmationType.values.byName(
                    map(row.value)['type']! as String,
                  ),
                  word(map(row.value)['label']),
                  {
                    if (map(row.value)['codes'] case final Object codes)
                      for (final code in map(codes).entries)
                        code.key: word(code.value),
                  },
                ),
            },
          ),
      },
    );
  }

  /// Pointer to the content in the operation's input.
  final String content;

  /// Pointer where the evidence is put, for an application that checks it.
  final String? evidence;

  /// Whether the phone computes the challenge itself.
  final bool ownChallenge;

  /// Whether the application checks the signature.
  final bool byApplication;

  /// Whether to refuse, and not only warn, while somebody may be watching.
  final bool refuseWatched;

  /// What may be confirmed, by act.
  final Map<String, ConfirmationActSpec> acts;
}

/// A line of a confirmation: a label and a value as they stand on the screen.
final class ConfirmationLine {
  /// Creates a line.
  const ConfirmationLine(this.label, this.value, {this.leftToRight = false});

  /// The label.
  final String label;

  /// The value.
  final String value;

  /// Whether the value is written from left to right in every language, such
  /// as an account number.
  final bool leftToRight;
}

/// A content as a person reads it.
final class SpokenConfirmation {
  const SpokenConfirmation._(this.title, this.lines, this.locale);

  /// Says [content] with the words of [spec] in the language of [locale].
  /// Anything the declaration does not name, or that has no word in this
  /// language, is refused: a person never confirms what the sheet cannot say.
  factory SpokenConfirmation(
    ConfirmationContent content,
    ConfirmationSpec spec,
    PluxLocaleState locale, {
    Duration? utcOffset,
  }) {
    final act = spec.acts[content.act];
    if (act == null) throw _unsaid('the act');
    String say(ConfirmationWord? word) {
      final text = word?[locale.tag];
      if (text == null || text.isEmpty) throw _unsaid('a word');
      return text;
    }

    final formatter = _Formatter(locale, utcOffset);
    final lines = <ConfirmationLine>[];
    for (final row in content.rows) {
      final declared = act.rows[row.key];
      if (declared == null || declared.type != row.type) throw _unsaid('a row');
      final word = row.word == null ? null : say(declared.words[row.word]);
      lines.add(
        ConfirmationLine(
          say(declared.label),
          formatter.format(row, word),
          leftToRight:
              row.type == ConfirmationType.account ||
              row.type == ConfirmationType.phone,
        ),
      );
    }
    return SpokenConfirmation._(say(act.title), lines, locale);
  }

  static PluxException _unsaid(String what) => PluxException(
    PluxErrorCode.scaDynamicLinkingMismatch,
    '$what of the confirmation is not declared by this release in this '
    'language; it is neither shown nor signed',
  );

  /// The title.
  final String title;

  /// The lines, all of which are shown.
  final List<ConfirmationLine> lines;

  /// The language and its formats.
  final PluxLocaleState locale;

  /// The label and value of every line, as the signature covers them.
  List<(String, String)> get rows => [
    for (final l in lines) (l.label, l.value),
  ];

  @override
  String toString() => 'SpokenConfirmation([redacted])';
}

/// Writes each type of value for a language.
final class _Formatter {
  _Formatter(this.locale, this.utcOffset);

  final PluxLocaleState locale;
  final Duration? utcOffset;

  PluxLocaleData get _data =>
      locale.data ??
      (throw const PluxException(
        PluxErrorCode.scaDynamicLinkingMismatch,
        'the formats of the language are not loaded, so the confirmation '
        'cannot be shown; it is not signed',
      ));

  String format(ConfirmationRow row, String? word) => switch (row.type) {
    ConfirmationType.amount => _amount(row.value),
    ConfirmationType.number => _data.formatNumber(PluxDecimal.parse(row.value)),
    ConfirmationType.percent => _percent(row.value),
    ConfirmationType.date => _day(row.value),
    ConfirmationType.instant => _instant(row.value),
    ConfirmationType.schedule => _schedule(row.value, word!),
    ConfirmationType.code => word!,
    ConfirmationType.account ||
    ConfirmationType.phone ||
    ConfirmationType.name ||
    ConfirmationType.text => row.value,
  };

  // All decimals that are signed are shown, and the code of the currency
  // instead of its sign, which several currencies share.
  String _amount(String value) {
    final [number, currency] = value.split(' ');
    final point = number.indexOf('.');
    final decimals = point < 0 ? 0 : number.length - point - 1;
    final digits = FractionDigits(decimals, decimals);
    final amount = PluxDecimal.parse(number);
    return currency.length == 3 && !currency.contains(RegExp('[0-9]'))
        ? _data.formatMoney(
            amount,
            currency,
            MoneyOptions(display: CurrencyDisplay.code, fraction: digits),
          )
        : '${_data.formatNumber(amount, NumberOptions(fraction: digits))} '
              '$currency';
  }

  String _percent(String value) {
    final point = value.indexOf('.');
    final decimals = point < 0 ? 0 : value.length - point - 1;
    return _data.formatPercent(
      PluxDecimal.parse(value).shift(-2),
      NumberOptions(fraction: FractionDigits(decimals, decimals)),
    );
  }

  // In the calendar of the person, with the Gregorian date beside it, which
  // is the one that is signed.
  String _day(String value) {
    final [year, month, day] = [for (final p in value.split('-')) int.parse(p)];
    final gregorian = _data.formatDate(
      PluxCalendarDate.gregorian(year, month, day),
      gregorianId,
      const PluxDateOptions(dateStyle: 'long'),
    );
    final own = calendarSystem(locale.calendar);
    final civil = calendarSystem(gregorianId);
    if (own == null || civil == null || own.id == gregorianId) return gregorian;
    final shown = _data.formatDate(
      pluxCalendarDate(own, civil.toJdn(CalendarYmd(year, month, day))),
      own.id,
      const PluxDateOptions(dateStyle: 'long'),
    );
    return '$shown ($gregorian)';
  }

  String _instant(String value) {
    final utc = DateTime.parse(value);
    final offset = utcOffset ?? utc.toLocal().timeZoneOffset;
    final t = utc.add(offset);
    String two(int n) => n.toString().padLeft(2, '0');
    final minutes = offset.inMinutes.abs();
    final zone =
        'UTC${offset.isNegative ? '-' : '+'}${two(minutes ~/ 60)}:'
        '${two(minutes % 60)}';
    final time = _data.formatDate(
      PluxCalendarDate.gregorian(
        t.year,
        t.month,
        t.day,
        t.hour,
        t.minute,
        t.second,
      ),
      gregorianId,
      const PluxDateOptions(timeStyle: 'medium'),
    );
    final day = '${'${t.year}'.padLeft(4, '0')}-${two(t.month)}-${two(t.day)}';
    return '${_day(day)}, $time $zone';
  }

  String _schedule(String value, String rhythm) {
    final [_, times, last] = value.split(';');
    return [
      rhythm,
      if (times != '-')
        locale.strings.plural(
          'plux.confirm.times',
          int.parse(times),
          data: _data,
        ),
      if (last != '-')
        locale.strings['plux.confirm.until'].replaceAll('{date}', _day(last)),
    ].join(', ');
  }
}
