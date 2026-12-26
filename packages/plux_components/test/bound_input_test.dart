// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

// PhoneInput and IbanInput bound to state keep what is typed (WGT-020,
// STA-010, E-A-L23). They fire an empty value while the text is no valid
// number; that value came back through the state and emptied the field, and a
// valid number typed without its country code was rewritten under the caret.

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_components/plux_components.dart';
import 'package:plux_flutter/plux_flutter.dart';

import '../../plux_flutter/test/support/compile.dart';
import '../../plux_flutter/test/support/harness.dart';

String _uuid(int n) =>
    '01c0c4a1-2301-7000-8f52-${n.toRadixString(16).padLeft(12, '0')}';

Map<String, Object?> _write(String to, Object? value) => {
  'steps': [
    {
      'id': 'write',
      'action': 'setState',
      'input': {'path': 'page.$to', 'value': value},
    },
  ],
};

Map<String, Object?> _input(int n, String type, String entry) => {
  'id': _uuid(n),
  'type': type,
  'props': {
    'value': {r'$expr': 'page.$entry'},
    if (type == 'PhoneInput') 'region': 'DE',
  },
  'events': {
    'onChanged': _write(entry, {r'$expr': 'event'}),
  },
};

Map<String, Object?> _button(int n, String label, String to, String value) => {
  'id': _uuid(n),
  'type': 'FilledButton',
  'events': {'onPressed': _write(to, value)},
  'slots': {
    'child': {
      'id': _uuid(n + 1),
      'type': 'Text',
      'props': {'data': label},
    },
  },
};

const _iban = 'DE89370400440532013000';

final Map<String, Object?> _page = {
  'id': _uuid(1),
  'key': 'bound',
  'kind': 'page',
  'pageKind': 'screen',
  'route': 'bound',
  'schemaVersion': '1.0.0',
  'title': 'bound',
  'state': [
    {'id': _uuid(2), 'name': 'phone', 'type': 'string', 'default': ''},
    {'id': _uuid(3), 'name': 'iban', 'type': 'string', 'default': ''},
  ],
  'root': {
    'id': _uuid(4),
    'type': 'Scaffold',
    'slots': {
      'body': {
        'id': _uuid(5),
        'type': 'Column',
        'children': [
          _input(10, 'PhoneInput', 'phone'),
          _input(11, 'IbanInput', 'iban'),
          _button(20, 'Clear phone', 'phone', ''),
          _button(22, 'My phone', 'phone', '+4915123456789'),
          _button(24, 'My account', 'iban', _iban),
        ],
      },
    },
  },
};

void main() {
  late Harness h;
  setUp(() async => h = await Harness.create());
  tearDown(() => h.close());

  Future<void> show(WidgetTester tester) async {
    final bundles = await tester.runAsync(
      () => compileDocuments('widgets', (dir) {
        addPage(dir, 'gallery', _page);
      }),
    );
    await tester.runAsync(
      () => h.startFrom(
        bundles!['']!,
        {'gallery': bundles['gallery']!},
        widgetPackages: const [PluxComponents()],
      ),
    );
    await tester.pumpWidget(
      const MaterialApp(home: PluxScope(child: PluxView('bound'))),
    );
    await settle(tester);
  }

  TextEditingValue value(WidgetTester tester, int i) => tester
      .widget<EditableText>(find.byType(EditableText).at(i))
      .controller
      .value;

  Future<void> type(WidgetTester tester, int i, String text) async {
    await tester.enterText(find.byType(EditableText).at(i), text);
    await settle(tester);
    expect(value(tester, i).text, text);
    expect(
      value(tester, i).selection,
      TextSelection.collapsed(offset: text.length),
    );
  }

  testWidgets('PhoneInput bound to state keeps what is typed while the number '
      'becomes valid and stops being so [WGT-020] [STA-010] (E-A-L23)', (
    tester,
  ) async {
    await show(tester);
    await type(tester, 0, '1512345678');
    await type(tester, 0, '15123456789');
    await type(tester, 0, '15123');
    await type(tester, 0, '15123456789');
    await tester.tap(find.text('Clear phone'));
    await settle(tester);
    expect(value(tester, 0).text, '');
    await tester.tap(find.text('My phone'));
    await settle(tester);
    expect(value(tester, 0).text, '+4915123456789');
    expect(h.errors.where((e) => e.code != PluxErrorCode.syncFailed), isEmpty);
  });

  testWidgets('a number the app wrote can be typed over and cleared [WGT-020] '
      '[STA-010] (E-A-L23)', (tester) async {
    await show(tester);
    await tester.tap(find.text('My phone'));
    await settle(tester);
    await type(tester, 0, '15123456789');
    await tester.tap(find.text('Clear phone'));
    await settle(tester);
    expect(value(tester, 0).text, '');
    expect(h.errors.where((e) => e.code != PluxErrorCode.syncFailed), isEmpty);
  });

  testWidgets('IbanInput bound to state keeps what is typed when a valid '
      'number loses a digit [WGT-020] [STA-010] (E-A-L23)', (tester) async {
    await show(tester);
    await type(tester, 1, 'DE89 3704 0044 0532 0130 00');
    await type(tester, 1, 'DE89 3704 0044 0532 0130 0');
    await tester.tap(find.text('My account'));
    await settle(tester);
    expect(value(tester, 1).text, 'DE89 3704 0044 0532 0130 00');
    expect(h.errors.where((e) => e.code != PluxErrorCode.syncFailed), isEmpty);
  });
}
