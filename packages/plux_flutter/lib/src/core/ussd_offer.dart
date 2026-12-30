// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// The offer to continue over USSD when the phone has no data connection
/// (USSD-036): a bar over the page that opens the dialler on Android and
/// shows the code elsewhere. Nothing of the page or its state goes with it.
library;

import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:plux_flutter/src/device/platform.dart';

/// The texts of the offer by language; the runtime's other strings come
/// from the bundle, but this one has to be there however the release was
/// built. Keys: `message`, `dial`, `copy`, `copied`, `later`.
const Map<String, Map<String, String>> ussdOfferStrings = {
  'en': {
    'message': 'No data connection. You can continue without it.',
    'dial': 'Dial {code}',
    'copy': 'Copy code',
    'copied': 'Code copied',
    'later': 'Not now',
  },
  'am': {
    'message': 'የዳታ ግንኙነት የለም። ያለ እሱ መቀጠል ይችላሉ።',
    'dial': '{code} ይደውሉ',
    'copy': 'ኮዱን ቅዳ',
    'copied': 'ኮዱ ተቀድቷል',
    'later': 'አሁን አይደለም',
  },
  'ar': {
    'message': 'لا يوجد اتصال بالبيانات. يمكنك المتابعة بدونه.',
    'dial': 'اتصل بالرمز {code}',
    'copy': 'نسخ الرمز',
    'copied': 'تم نسخ الرمز',
    'later': 'ليس الآن',
  },
  'de': {
    'message': 'Keine Datenverbindung. Sie können auch ohne sie fortfahren.',
    'dial': '{code} wählen',
    'copy': 'Code kopieren',
    'copied': 'Code kopiert',
    'later': 'Nicht jetzt',
  },
};

/// Lays the offer over a page, at most once while the page is mounted.
final class PluxUssdOffer extends StatefulWidget {
  /// Creates the offer's place over [child].
  const PluxUssdOffer({
    super.key,
    required this.failures,
    required this.dialString,
    required this.language,
    required this.offlineNow,
    required this.observe,
    required this.child,
  });

  /// Ticks when a request fails for lack of a connection.
  final Listenable failures;

  /// The page's dial string, or null when there is none or the host
  /// switched the offer off.
  final String? Function() dialString;

  /// The language of the texts.
  final String Function() language;

  /// Whether the runtime already knows the phone is offline.
  final bool Function() offlineNow;

  /// Tells the host what happened: `shown`, `dialled`, `copied` or
  /// `dismissed`.
  final void Function(String action) observe;

  /// The page.
  final Widget child;

  /// Shows the offer for the page around [context] in place of a message
  /// about the connection; whether it is showing.
  static bool take(BuildContext context) =>
      context.findAncestorStateOfType<_PluxUssdOfferState>()?._offer() ?? false;

  @override
  State<PluxUssdOffer> createState() => _PluxUssdOfferState();
}

final class _PluxUssdOfferState extends State<PluxUssdOffer> {
  String? _code;
  bool _offered = false;
  bool _showCode = false;
  bool _copied = false;

  @override
  void initState() {
    super.initState();
    widget.failures.addListener(_offer);
    if (widget.offlineNow()) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) _offer();
      });
    }
  }

  @override
  void dispose() {
    widget.failures.removeListener(_offer);
    super.dispose();
  }

  bool _offer() {
    // A page covered by another route says nothing; it may be shown again.
    if (!mounted || !(ModalRoute.of(context)?.isCurrent ?? true)) return false;
    if (_offered) return _code != null;
    final code = widget.dialString();
    if (code == null) return false;
    _offered = true;
    setState(() {
      _code = code;
      _showCode = Theme.of(context).platform != TargetPlatform.android;
    });
    widget.observe('shown');
    return true;
  }

  Future<void> _dial(String code) async {
    if (await openDialler(code)) {
      widget.observe('dialled');
      if (mounted) setState(() => _code = null);
    } else if (mounted) {
      setState(() => _showCode = true);
    }
  }

  Future<void> _copy(String code) async {
    await Clipboard.setData(ClipboardData(text: code));
    widget.observe('copied');
    if (mounted) setState(() => _copied = true);
  }

  @override
  Widget build(BuildContext context) {
    final code = _code;
    return Stack(
      fit: StackFit.passthrough,
      // Not directional: a page may be built without a Directionality.
      alignment: Alignment.topLeft,
      children: [
        widget.child,
        if (code != null)
          Positioned(left: 0, right: 0, bottom: 0, child: _bar(code)),
      ],
    );
  }

  Widget _bar(String code) {
    final language = widget.language();
    final s = ussdOfferStrings[language] ?? ussdOfferStrings['en']!;
    // A code reads left to right also inside right-to-left text.
    final shown = '\u2066$code\u2069';
    final dial = s['dial']!.replaceAll('{code}', shown);
    return Directionality(
      textDirection: language == 'ar' ? TextDirection.rtl : TextDirection.ltr,
      child: Semantics(
        container: true,
        liveRegion: true,
        child: Material(
          elevation: 6,
          child: SafeArea(
            top: false,
            child: Padding(
              padding: const EdgeInsets.all(12),
              child: Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  Text(s['message']!),
                  if (_showCode)
                    Text(
                      code,
                      textDirection: TextDirection.ltr,
                      textAlign: TextAlign.center,
                      style: Theme.of(context).textTheme.headlineSmall,
                    ),
                  OverflowBar(
                    alignment: MainAxisAlignment.end,
                    children: [
                      TextButton(
                        onPressed: () {
                          widget.observe('dismissed');
                          setState(() => _code = null);
                        },
                        child: Text(s['later']!),
                      ),
                      FilledButton(
                        onPressed: () =>
                            unawaited(_showCode ? _copy(code) : _dial(code)),
                        child: Text(
                          !_showCode ? dial : s[_copied ? 'copied' : 'copy']!,
                        ),
                      ),
                    ],
                  ),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}
