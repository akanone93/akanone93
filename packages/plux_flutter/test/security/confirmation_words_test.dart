// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/src/errors/plux_exception.dart';
import 'package:plux_flutter/src/l10n/locale_controller.dart';
import 'package:plux_flutter/src/security/confirmation.dart';
import 'package:plux_flutter/src/security/confirmation_words.dart';

import 'confirmation_support.dart';

final Matcher _refused = throwsA(
  isA<PluxException>().having(
    (e) => e.code,
    'code',
    PluxErrorCode.scaDynamicLinkingMismatch,
  ),
);

/// One value of [type] as the sheet writes it in the language of [locale].
String _value(ConfirmationType type, String value, PluxLocaleState locale) {
  final spoken = SpokenConfirmation(
    parseContent({
      'act': 'a',
      'rows': [
        {'key': 'r', 'type': type.name, 'value': value},
      ],
    }),
    ConfirmationSpec(
      content: '/content',
      acts: {
        'a': (
          title: {locale.tag: 'T'},
          rows: {
            'r': ConfirmationRowSpec(
              type,
              {locale.tag: 'L'},
              {
                for (final w in ['monthly', 'open']) w: {locale.tag: '<$w>'},
              },
            ),
          },
        ),
      },
    ),
    locale,
    utcOffset: const Duration(hours: 3),
  );
  return spoken.lines.single.value;
}

// Verifies: SEC-028.
void main() {
  test('says a content with the words of the release, in its language', () {
    for (final (locale, title, lines) in [
      (
        localeState('en'),
        'Delete archive',
        [('Name', 'Reports 2024'), ('Files', '1,284'), ('State', 'In use')],
      ),
      (
        localeState('ar'),
        'حذف الأرشيف',
        [
          ('الاسم', 'Reports 2024'),
          ('الملفات', '1,284'),
          ('الحالة', 'قيد الاستخدام'),
        ],
      ),
    ]) {
      final spoken = SpokenConfirmation(archive(), archiveSpec(), locale);
      expect(spoken.title, title);
      expect(spoken.rows, lines);
      expect('$spoken', isNot(contains('Reports')));
    }
  });

  test('writes every value itself, by its type', () {
    final en = localeState('en');
    for (final (type, value, want) in [
      (ConfirmationType.amount, '1250000.00 ETB', 'ETB 1,250,000.00'),
      (ConfirmationType.amount, '0.5 USD', 'USD 0.5'),
      (ConfirmationType.amount, '1.250 KWD', 'KWD 1.250'),
      (ConfirmationType.amount, '300 POINTS', '300 POINTS'),
      (ConfirmationType.number, '1284', '1,284'),
      (ConfirmationType.percent, '1.5', '1.5%'),
      (ConfirmationType.percent, '0.0001', '0.0001%'),
      (ConfirmationType.date, '2027-01-31', 'January 31, 2027'),
      (
        ConfirmationType.instant,
        '2026-12-31T22:15:04.120Z',
        'January 1, 2027, 1:15:04 AM UTC+03:00',
      ),
      (
        ConfirmationType.schedule,
        'monthly;12;2027-12-31',
        '<monthly>, 12 times, until December 31, 2027',
      ),
      (ConfirmationType.schedule, 'monthly;-;-', '<monthly>'),
      (ConfirmationType.code, 'open', '<open>'),
      (ConfirmationType.phone, '+251911223344', '+251911223344'),
      (ConfirmationType.account, 'CBE 1000', 'CBE 1000'),
    ]) {
      // The data of CLDR parts some of them with other spaces.
      expect(
        _value(type, value, en).replaceAll(RegExp(r'\s'), ' '),
        want,
        reason: '${type.name} $value',
      );
    }
  });

  test('puts the Gregorian date beside that of the calendar', () {
    final am = localeState('am', calendar: 'ethiopic');
    final shown = _value(ConfirmationType.date, '2026-09-11', am);
    expect(shown, contains('2019'));
    expect(shown, contains('2026'));
  });

  test('refuses what the release has no word for', () {
    final en = localeState('en');
    final spec = archiveSpec();
    void refused(Map<String, Object?> change, [PluxLocaleState? locale]) {
      expect(
        () => SpokenConfirmation(
          parseContent({...archiveContent, ...change}),
          spec,
          locale ?? en,
        ),
        _refused,
        reason: jsonEncode(change),
      );
    }

    refused({}, localeState('de'));
    refused({'act': 'archive_keep'});
    for (final row in [
      {'key': 'owner', 'type': 'text', 'value': 'x'},
      {'key': 'name', 'type': 'name', 'value': 'x'},
      {'key': 'state', 'type': 'code', 'value': 'sold'},
    ]) {
      refused({
        'rows': [row],
      });
    }
  });

  test('refuses to show a language whose formats are not loaded', () {
    expect(
      () => SpokenConfirmation(
        archive(),
        archiveSpec(),
        const PluxLocaleState(tag: 'en', chain: ['en']),
      ),
      _refused,
    );
  });

  test('reads what the compiler wrote, and nothing else', () {
    final spec = ConfirmationSpec.read(archiveJson);
    expect(spec.byApplication && spec.ownChallenge, isTrue);
    expect(spec.refuseWatched, isFalse);
    expect(spec.acts['archive_delete']!.rows['state']!.words['in_use'], {
      'en': 'In use',
      'ar': 'قيد الاستخدام',
    });
    for (final change in <Map<String, Object?>>[
      {'verify': 'nobody'},
      {'obscured': 'ignore'},
      {'acts': null},
      {'content': 7},
    ]) {
      expect(
        () => ConfirmationSpec.read({...archiveJson, ...change}),
        throwsA(anything),
        reason: '$change',
      );
    }
  });
}
