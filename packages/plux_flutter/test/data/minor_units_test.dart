// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/src/data/failure.dart';
import 'package:plux_flutter/src/data/mapping.dart';
import 'package:plux_flutter/src/pxl/decimal.dart';
import 'package:plux_flutter/src/pxl/types.dart';
import 'package:plux_flutter/src/pxl/values.dart';

void main() {
  final vectors = jsonDecode(
    File('../../schema/testdata/data/minor_units.json').readAsStringSync(),
  ) as Map<String, Object?>;
  List<List<Object?>> rows(String name) => [
    for (final r in vectors[name]! as List) (r as List).cast(),
  ];
  final money = PxlType.parse('money', (_) => null);
  Object? read(Object? v) =>
      mapJson(money, v, 'response', MoneyForm.minorUnits);

  test('minor units are read as the shared vectors say [DAT-005]', () {
    for (final [code, units, amount] in rows('read')) {
      final v = {'currencyCode': code, 'minorUnits': units, 'note': 'x'};
      if (amount == null) {
        expect(() => read(v), throwsA(isA<DataFailure>()), reason: '$v');
      } else {
        final m = read(v)! as Money;
        expect((m.amount.toString(), m.currency), (amount, code));
      }
    }
  });

  test('amounts are sent as the shared vectors say, never rounded '
      '[DAT-005]', () {
    for (final [code, amount, units] in rows('write')) {
      final v = {
        'list': [Money(Decimal.tryParse(amount! as String)!, code! as String)],
      };
      if (units == null) {
        expect(
          () => wireJson(v, MoneyForm.minorUnits),
          throwsA(isA<DataFailure>()),
          reason: '$v',
        );
      } else {
        expect(wireJson(v, MoneyForm.minorUnits), {
          'list': [
            {'currencyCode': code, 'minorUnits': units},
          ],
        });
      }
    }
  });

  test('a source reads only the form it names [DAT-005]', () {
    expect(
      () => read({'amount': '1', 'currency': 'EUR'}),
      throwsA(isA<DataFailure>()),
    );
    expect(
      () => mapJson(money, {'currencyCode': 'EUR', 'minorUnits': '1'}),
      throwsA(isA<DataFailure>()),
    );
  });
}
