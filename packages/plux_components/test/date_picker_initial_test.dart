// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'package:flutter/cupertino.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_components/src/cupertino.dart';

void main() {
  DateTime at({
    DateTime? initial,
    DateTime? min,
    DateTime? max,
    CupertinoDatePickerMode mode = CupertinoDatePickerMode.date,
    int minimumYear = 1,
    int? maximumYear,
    int interval = 1,
  }) => datePickerInitial(
    initial: initial,
    min: min,
    max: max,
    mode: mode,
    minimumYear: minimumYear,
    maximumYear: maximumYear,
    interval: interval,
  );

  test(
    'a date picker with no initial date opens within its minimum and maximum '
    'year [WGT-020]',
    () {
      // Clinic's slot page sets minimumYear 2026 and no initial date: the
      // picker opened at 2000, which Flutter refuses in date mode, and the
      // page showed "Content unavailable" (build log row 425).
      expect(at(minimumYear: 2026).year, 2026);
      expect(
        at(mode: CupertinoDatePickerMode.monthYear, minimumYear: 2026).year,
        2026,
      );
      expect(
        at(initial: DateTime.utc(2031, 5, 4), maximumYear: 2030),
        DateTime.utc(2030, 5, 4),
      );
      expect(
        at(initial: DateTime.utc(2027, 3, 9), minimumYear: 2026),
        DateTime.utc(2027, 3, 9),
      );
    },
  );

  test('the years bound only the modes that show years; dates and minutes as '
      'before [WGT-020]', () {
    // minimumYear and maximumYear apply to the date and month-year modes.
    expect(
      at(mode: CupertinoDatePickerMode.time, minimumYear: 2026),
      DateTime.utc(2000),
    );
    expect(
      at(
        initial: DateTime.utc(2025, 1, 1),
        min: DateTime.utc(2026, 2, 3),
        minimumYear: 2026,
      ),
      DateTime.utc(2026, 2, 3),
    );
    expect(
      at(
        mode: CupertinoDatePickerMode.dateAndTime,
        initial: DateTime.utc(2026, 1, 1, 9, 37),
        interval: 15,
      ),
      DateTime.utc(2026, 1, 1, 9, 30),
    );
  });
}
