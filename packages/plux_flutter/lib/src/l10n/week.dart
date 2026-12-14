// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// The first day of a locale's week (I18N-004), for
/// `MaterialLocalizations.firstDayOfWeekIndex`: neither Flutter's ARB files
/// (the `flutter` map) nor the reduced CLDR data carry it. Flutter's own
/// localizations read it from `intl`'s date symbols, which give CLDR's week
/// data by locale; this table holds those values (`intl` 0.20.3, the
/// version Flutter 3.47's `flutter_localizations` resolves) where they are
/// not Monday, CLDR's default.
library;

/// Locales whose week does not start on Monday, by language and by
/// language and region where the region differs from its language; 0 is
/// Sunday and 6 Saturday, as Flutter counts.
const Map<String, int> _firstDays = {
  'af': 0,
  'am': 0,
  'ar': 6,
  'as': 0,
  'bn': 0,
  'en': 0,
  'en-AU': 1,
  'en-GB': 1,
  'en-IE': 1,
  'en-MY': 1,
  'en-NZ': 1,
  'es-MX': 0,
  'es-US': 0,
  'fa': 6,
  'fil': 0,
  'fr-CA': 0,
  'gu': 0,
  'haw': 0,
  'he': 0,
  'hi': 0,
  'id': 0,
  'ja': 0,
  'km': 0,
  'kn': 0,
  'ko': 0,
  'lo': 0,
  'ml': 0,
  'mr': 0,
  'mt': 0,
  'my': 0,
  'ne': 0,
  'or': 0,
  'pa': 0,
  'ps': 6,
  'pt': 0,
  'ta': 0,
  'te': 0,
  'th': 0,
  'tl': 0,
  'ur': 0,
  'zh-HK': 0,
  'zh-TW': 0,
  'zu': 0,
};

/// The first day of the week of the BCP 47 [tag] (such as `de-DE` or
/// `en-GB`), 0 for Sunday to 6 for Saturday: the value of its language and
/// region, else of its language, else Monday.
int firstDayOfWeek(String tag) {
  final parts = tag.split(RegExp('[-_]'));
  final language = parts.first.toLowerCase();
  for (final p in parts.skip(1)) {
    final region = p.length == 2 || (p.length == 3 && int.tryParse(p) != null);
    if (region) {
      final byRegion = _firstDays['$language-${p.toUpperCase()}'];
      if (byRegion != null) return byRegion;
      break;
    }
  }
  return _firstDays[language] ?? DateTime.monday;
}
