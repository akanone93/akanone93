// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// The runtime's own user-facing strings (ADR-0066 § Runtime, ACT-020,
/// I18N-004): the fallback panel, the not-found page and the labels the
/// Layer 2 components show when a document gives none. English is built in;
/// other locales come from the `plux.`-prefixed keys of the locale's
/// Flutter-style string map, so the compiler can include them later.
library;

import 'package:flutter/widgets.dart';
import 'package:plux_flutter/src/l10n/l10n.dart';

/// The built-in English strings by key. Every key is in the `plux.`
/// namespace so it can sit beside Flutter's own ARB keys in one map.
const Map<String, String> englishRuntimeStrings = {
  'plux.fallback.unavailable': 'Content unavailable',
  'plux.update.required': 'An update is required to continue',
  'plux.action.network': 'Check your connection and try again.',
  'plux.action.timeout': 'This is taking too long. Please try again.',
  'plux.action.permission': 'Permission is needed to do this.',
  'plux.action.error': 'Something went wrong. Please try again.',
  'plux.router.notFound': 'Page not found',
  'plux.wizard.back': 'Back',
  'plux.wizard.next': 'Next',
  'plux.wizard.submit': 'Submit',
  'plux.confirm.cancel': 'Cancel',
  'plux.confirm.confirm': 'Confirm',
  'plux.confirm.refused':
      'Another app may see or cover this screen. Close it to confirm.',
  'plux.confirm.scroll': 'Read to the end to confirm',
  'plux.confirm.times.few': '{n} times',
  'plux.confirm.times.many': '{n} times',
  'plux.confirm.times.one': '{n} time',
  'plux.confirm.times.other': '{n} times',
  'plux.confirm.times.two': '{n} times',
  'plux.confirm.times.zero': '{n} times',
  'plux.confirm.until': 'until {date}',
  'plux.confirm.watched': 'Another app may see or cover this screen. Close it, or confirm only if you trust it.',
  'plux.pager.done': 'Done',
  'plux.amount.outOfRange': 'Amount out of range',
  'plux.map.zoomIn': 'Zoom in',
  'plux.map.zoomOut': 'Zoom out',
  'plux.masked.reveal': 'Reveal',
  'plux.picker.search': 'Search',
  'plux.phone.invalid': 'Invalid phone number',
  'plux.iban.invalid': 'Invalid IBAN',
  'plux.cart.subtotal': 'Subtotal',
  'plux.cart.tax': 'Tax',
  'plux.cart.total': 'Total',
  'plux.cart.checkout': 'Checkout',
  'plux.product.addToCart': 'Add to cart',
  'plux.stepper.decrease': 'Decrease',
  'plux.stepper.increase': 'Increase',
  'plux.uploader.choose': 'Choose file',
  'plux.uploader.upload': 'Upload',
  'plux.rating.of': 'of',
  'plux.rating.stars.zero': '{n} stars',
  'plux.rating.stars.one': '{n} star',
  'plux.rating.stars.two': '{n} stars',
  'plux.rating.stars.few': '{n} stars',
  'plux.rating.stars.many': '{n} stars',
  'plux.rating.stars.other': '{n} stars',
  'plux.price.was': 'was',
  'plux.timeline.done': 'done',
  'plux.timeline.current': 'current step',
  'plux.timeline.pending': 'pending',
  'plux.timeline.failed': 'failed',
  'plux.validation.required': 'Required',
  'plux.validation.tooShort': 'At least {min} characters',
  'plux.validation.tooLong': 'At most {max} characters',
  'plux.validation.belowMin': 'Must be at least {min}',
  'plux.validation.aboveMax': 'Must be at most {max}',
  'plux.validation.pattern': 'Not in the expected format',
  'plux.validation.email': 'Not a valid email address',
  'plux.validation.phone': 'Not a valid phone number',
  'plux.validation.iban': 'Not a valid IBAN',
  'plux.validation.tooManyDecimals': 'At most {max} decimal places',
  'plux.validation.tooManyDigits':
      'At most {max} digits before the decimal point',
  'plux.validation.notANumber': 'Not a number',
  'plux.validation.unchecked': 'Could not be checked',
  'plux.validation.invalid': 'Invalid',
  'plux.otp.label': 'One-time code',
  'plux.kyc.documentHint': 'Fit the whole document inside the frame.',
  'plux.kyc.selfieHint': 'Center your face in the oval.',
  'plux.kyc.take': 'Take photo',
  'plux.kyc.retake': 'Retake',
  'plux.kyc.use': 'Use photo',
  'plux.kyc.good': 'The photo looks good.',
  'plux.kyc.blurry':
      'The photo is blurry. Hold the camera steady and retake it.',
  'plux.kyc.dark':
      'The photo is too dark. Move to a brighter place and retake it.',
  'plux.kyc.bright': 'The photo is too bright. Avoid glare and retake it.',
  'plux.kyc.notGood': 'The photo is not good enough.',
  'plux.pin.entered': '{entered} of {length} digits entered',
  'plux.pin.delete': 'Delete',
  'plux.countdown.days': '{n}d',
  'plux.countdown.hours': '{n}h',
  'plux.countdown.minutes': '{n}m',
  'plux.countdown.seconds': '{n}s',
  'plux.scanner.detected': 'Code read',
  'plux.scanner.retry': 'Try again',
  'plux.scanner.torchOn': 'Turn the torch on',
  'plux.scanner.torchOff': 'Turn the torch off',
  'plux.scanner.denied': 'The camera permission was denied',
  'plux.scanner.unsupported': 'Scanning is not available on this device',
  'plux.scanner.failed': 'The camera cannot be used',
  'plux.scanner.inUse': 'The camera is in use by another scanner',
  'plux.otp.invalid': 'That is not a valid code.',
  'plux.secure.show': 'Show',
  'plux.secure.hide': 'Hide',
  'plux.masked.hidden': 'Hidden value',
  'plux.masked.show': 'Show value',
  'plux.masked.hide': 'Hide value',
  'plux.lock.title': 'Locked',
  'plux.lock.unlock': 'Unlock',
  'plux.lock.reason': 'Unlock to continue',
  'plux.lock.noScreenLock': 'Set up a screen lock on this device to continue.',
  'plux.lock.failed': 'That did not work. Try again.',
  'plux.lock.confirm': 'Confirm that it is you to continue.',
  'plux.chart.label': 'Label',
  'plux.chart.series': '{name}: {count} values, first {first}, last {last}, lowest {min}, highest {max}',
  'plux.chart.slice': '{label}: {value}, {percent} percent',
  'plux.chart.sparkline':
      '{count} values, first {first}, last {last}, lowest {min}, highest {max}',
};

/// The runtime strings of one locale: its own table over the English one.
@immutable
final class RuntimeStrings {
  /// Creates strings from a locale's [table]; keys it lacks read English.
  const RuntimeStrings([this.table = const {}]);

  /// English only.
  static const RuntimeStrings english = RuntimeStrings();

  /// The locale's `plux.` entries.
  final Map<String, String> table;

  /// The string of [key]; its English text when the locale has none, and
  /// the key's last segment never, so a key is not shown to a user: an
  /// unknown key reads as the empty string.
  String operator [](String key) =>
      table[key] ?? englishRuntimeStrings[key] ?? '';

  /// The plural string of [n] from the keys [base] + `.zero`, `.one`, `.two`,
  /// `.few`, `.many` and `.other`, the one of the plural category [data]
  /// gives [n] (English rules without data), `{n}` and each `{name}` of
  /// [args] replaced. A category the locale lacks reads as `.other`.
  String plural(
    String base,
    int n, {
    PluxLocaleData? data,
    Map<String, String> args = const {},
  }) {
    final category = data == null
        ? (n == 1 ? 'one' : 'other')
        : data.pluralCardinal(PluxDecimal.fromInt(n)).name;
    var s = this['$base.$category'];
    if (s.isEmpty) s = this['$base.other'];
    for (final e in {'n': '$n', ...args}.entries) {
      s = s.replaceAll('{${e.key}}', e.value);
    }
    return s;
  }

  /// The strings in scope at [context]; English when there is no scope.
  static RuntimeStrings of(BuildContext context) =>
      context
          .dependOnInheritedWidgetOfExactType<PluxRuntimeStringsScope>()
          ?.strings ??
      english;
}

/// Provides [RuntimeStrings] to its subtree.
final class PluxRuntimeStringsScope extends InheritedWidget {
  /// Creates the scope.
  const PluxRuntimeStringsScope({
    required this.strings,
    required super.child,
    super.key,
  });

  /// The strings of the active locale.
  final RuntimeStrings strings;

  @override
  bool updateShouldNotify(PluxRuntimeStringsScope oldWidget) =>
      oldWidget.strings.table != strings.table;
}
