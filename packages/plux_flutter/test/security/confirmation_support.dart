// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// "Delete archive" with three rows in two languages, for the tests of the
/// general confirmation.
library;

import 'dart:convert';
import 'dart:io';

import 'package:plux_flutter/src/l10n/l10n.dart';
import 'package:plux_flutter/src/l10n/locale_controller.dart';
import 'package:plux_flutter/src/security/confirmation.dart';
import 'package:plux_flutter/src/security/confirmation_words.dart';
import 'package:plux_flutter/src/verify/jcs.dart';

const Map<String, Object?> archiveContent = {
  'act': 'archive_delete',
  'rows': [
    {'key': 'name', 'type': 'text', 'value': 'Reports 2024'},
    {'key': 'files', 'type': 'number', 'value': '1284'},
    {'key': 'state', 'type': 'code', 'value': 'in_use'},
  ],
};

/// What the compiler writes into the bundle.
const Map<String, Object?> archiveJson = {
  'content': '/content',
  'evidence': '/evidence',
  'challenge': 'application',
  'verify': 'application',
  'acts': {
    'archive_delete': {
      'title': {'en': 'Delete archive', 'ar': 'حذف الأرشيف'},
      'rows': {
        'name': {
          'type': 'text',
          'label': {'en': 'Name', 'ar': 'الاسم'},
        },
        'files': {
          'type': 'number',
          'label': {'en': 'Files', 'ar': 'الملفات'},
        },
        'state': {
          'type': 'code',
          'label': {'en': 'State', 'ar': 'الحالة'},
          'codes': {
            'in_use': {'en': 'In use', 'ar': 'قيد الاستخدام'},
            'empty': {'en': 'Empty', 'ar': 'فارغ'},
          },
        },
      },
    },
  },
};

ConfirmationSpec archiveSpec([Map<String, Object?> change = const {}]) =>
    ConfirmationSpec.read({...archiveJson, ...change});

/// The canonical text of a content; [json] gives act and rows.
String contentText(Map<String, Object?> json) => canonicalJson({
  'ref': 'arc_1',
  'until': '2099-12-31T12:00:00.000Z',
  'v': '1',
  ...json,
});

ConfirmationContent parseContent(Map<String, Object?> json) =>
    ConfirmationContent.parse(
      utf8.encode(contentText(json)),
      maxRows: 12,
      maxBytes: 8192,
    );

ConfirmationContent archive() => parseContent(archiveContent);

/// The state of the language [tag] with its formats.
PluxLocaleState localeState(String tag, {String calendar = 'gregorian'}) =>
    PluxLocaleState(
      tag: tag,
      chain: [tag],
      calendar: calendar,
      data: PluxLocaleData.fromJson(
        jsonDecode(File('../../schema/l10n/cldr/$tag.json').readAsStringSync())
            as Map<String, Object?>,
      ),
    );
