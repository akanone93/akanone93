// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'package:flutter/cupertino.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/src/l10n/cldr_index.g.dart';
import 'package:plux_flutter/src/l10n/locale_controller.dart';
import 'package:plux_flutter/src/l10n/locale_host.dart';
import 'package:plux_flutter/src/l10n/scope.dart';
import 'package:plux_flutter/src/navigation/delegate.dart';
import 'package:plux_flutter/src/state/providers.dart';

import '../support/locale_bundle.dart';

Future<R> _inline<R>(R Function() work) async => work();

/// Page state that must survive a switch of locale.
final class _Counter extends StatefulWidget {
  const _Counter();

  @override
  State<_Counter> createState() => _CounterState();
}

final class _CounterState extends State<_Counter> {
  int taps = 0;

  @override
  Widget build(BuildContext context) => Column(
    children: [
      Text('taps $taps', key: const Key('taps')),
      Text(
        MaterialLocalizations.of(context).cancelButtonLabel,
        key: const Key('cancel'),
      ),
      Text(
        CupertinoLocalizations.of(context).copyButtonLabel,
        key: const Key('copy'),
      ),
      Text('${Directionality.of(context)}', key: const Key('direction')),
      Text(
        MaterialLocalizations.of(context).formatDecimal(1234),
        key: const Key('number'),
      ),
      Text(
        CupertinoLocalizations.of(context).datePickerYear(2026),
        key: const Key('year'),
      ),
      Text(
        PluxLocaleScope.calendarOf(context) ?? 'none',
        key: const Key('calendar'),
      ),
      TextButton(
        onPressed: () => setState(() => taps++),
        child: const Text('tap'),
      ),
    ],
  );
}

LocaleRelease _release({
  String calendar = 'gregorian',
  Set<String> nativeDigits = const {},
}) {
  const supported = ['en', 'de', 'ar', 'am', 'fa'];
  final payloads = {for (final t in supported) t: localePayload(t)};
  return LocaleRelease(
    id: 1,
    defaultLocale: 'en',
    supported: supported,
    index: cldrLocaleIndex,
    payload: (tag) => payloads[tag],
    calendar: calendar,
    nativeDigits: nativeDigits,
  );
}

ProviderContainer _container(LocaleRelease release, {Locale? host}) {
  final c = ProviderContainer(
    overrides: [
      localeReleaseProvider.overrideWithValue(release),
      localeOffloadProvider.overrideWithValue(_inline),
      localeSinkProvider.overrideWithValue(
        LocaleSink(report: (_) {}, record: (_, _) {}),
      ),
    ],
  );
  addTearDown(c.dispose);
  c
      .read(environmentProvider.notifier)
      .replace(PluxEnvironment(locale: host ?? const Locale('en')));
  return c;
}

Future<void> _show(
  WidgetTester tester,
  ProviderContainer c,
  Widget Function() page,
) async {
  await tester.pumpWidget(
    UncontrolledProviderScope(
      key: UniqueKey(),
      container: c,
      child: MaterialApp(
        home: Consumer(
          builder: (context, ref, _) => PluxLocaleHost(
            state: ref.watch(localeControllerProvider),
            child: Material(child: page()),
          ),
        ),
      ),
    ),
  );
  await tester.pump();
  await tester.pump();
}

String _text(WidgetTester tester, String key) =>
    tester.widget<Text>(find.byKey(Key(key))).data!;

void main() {
  testWidgets('switching from en to ar flips the direction and the texts '
      'without losing page state [I18N-005] [I18N-004]', (tester) async {
    final c = _container(_release());
    await _show(tester, c, _Counter.new);
    expect(_text(tester, 'cancel'), 'Cancel');
    expect(_text(tester, 'direction'), 'TextDirection.ltr');
    await tester.tap(find.text('tap'));
    await tester.tap(find.text('tap'));
    await tester.pump();
    expect(_text(tester, 'taps'), 'taps 2');
    final before = tester.state(find.byType(_Counter));

    c.read(localeControllerProvider.notifier).request(const Locale('ar'));
    await tester.pump();
    await tester.pump();
    await tester.pump();

    expect(_text(tester, 'cancel'), 'الإلغاء');
    expect(_text(tester, 'direction'), 'TextDirection.rtl');
    expect(_text(tester, 'taps'), 'taps 2');
    expect(identical(tester.state(find.byType(_Counter)), before), isTrue);
    expect(find.byType(Directionality).evaluate().isNotEmpty, isTrue);
    expect(
      tester.getTopRight(find.byKey(const Key('cancel'))).dx,
      greaterThan(0),
    );

    c.read(localeControllerProvider.notifier).request(const Locale('en'));
    await tester.pump();
    await tester.pump();
    expect(_text(tester, 'direction'), 'TextDirection.ltr');
    expect(_text(tester, 'taps'), 'taps 2');
  });

  testWidgets('Cupertino strings come from the flutter map too [I18N-004]', (
    tester,
  ) async {
    final c = _container(_release(), host: const Locale('de'));
    await _show(tester, c, _Counter.new);
    expect(_text(tester, 'copy'), 'Kopieren');
  });

  testWidgets('the Material date picker shows German strings and dates from '
      'the flutter map and the engine [I18N-004] [I18N-011]', (tester) async {
    final c = _container(_release(), host: const Locale('de'));
    await _show(
      tester,
      c,
      () => DatePickerDialog(
        initialDate: DateTime(2024, 3, 11),
        firstDate: DateTime(2024),
        lastDate: DateTime(2025),
      ),
    );
    expect(find.text('Abbrechen'), findsOneWidget);
    expect(find.text('OK'), findsOneWidget);
    expect(find.text('Datum auswählen'), findsOneWidget);
    expect(find.text('März 2024'), findsOneWidget);
    expect(find.text('Cancel'), findsNothing);
  });

  testWidgets('numbers are Latin unless the app opts the locale into its '
      'native digits [I18N-011]', (tester) async {
    final latin = _container(_release(), host: const Locale('fa'));
    await _show(tester, latin, _Counter.new);
    expect(_text(tester, 'number'), contains('1'));
    final native = _container(
      _release(nativeDigits: {'fa'}),
      host: const Locale('fa'),
    );
    await _show(tester, native, _Counter.new);
    expect(_text(tester, 'number'), contains('۱'));
  });

  testWidgets('the Cupertino date picker writes the year as a year, without '
      'grouping, in the locale digits [I18N-004] [I18N-011]', (tester) async {
    final en = _container(_release());
    await _show(tester, en, _Counter.new);
    expect(_text(tester, 'year'), '2026');
    final native = _container(
      _release(nativeDigits: {'fa'}),
      host: const Locale('fa'),
    );
    await _show(tester, native, _Counter.new);
    expect(_text(tester, 'year'), '۲۰۲۶');
  });

  // Build log row 476: German calendars started their weeks on Sunday.
  testWidgets("calendars start the week on the locale's first day "
      '[I18N-004] [I18N-011]', (tester) async {
    for (final (host, first) in [
      (const Locale('de'), DateTime.monday),
      (const Locale('de', 'DE'), DateTime.monday),
      (const Locale('en'), DateTime.sunday),
      (const Locale('en', 'US'), DateTime.sunday),
      (const Locale('en', 'GB'), DateTime.monday),
      (const Locale('ar'), DateTime.saturday),
      (const Locale('am', 'ET'), DateTime.sunday),
      (const Locale('fa'), DateTime.saturday),
    ]) {
      final c = _container(_release(), host: host);
      late int index;
      await _show(
        tester,
        c,
        () => Builder(
          builder: (context) {
            index = MaterialLocalizations.of(context).firstDayOfWeekIndex;
            return const SizedBox();
          },
        ),
      );
      // Flutter counts from Sunday (0); DateTime from Monday (1) to Sunday.
      expect(index, first % 7, reason: '$host');
    }
  });

  testWidgets('a German date picker puts Monday first [I18N-004]', (
    tester,
  ) async {
    final c = _container(_release(), host: const Locale('de'));
    await _show(
      tester,
      c,
      () => CalendarDatePicker(
        initialDate: DateTime(2026, 12, 10),
        firstDate: DateTime(2026),
        lastDate: DateTime(2027),
        onDateChanged: (_) {},
      ),
    );
    // The week's first column is Monday ("M"), not Sunday ("S"); 1 December
    // 2026, a Tuesday, is in the second column, under the first "D".
    final monday = tester.getCenter(find.text('M').first).dx;
    final sunday = tester.getCenter(find.text('S').last).dx;
    final first = tester.getCenter(find.text('1')).dx;
    final tuesday = tester.getCenter(find.text('D').first).dx;
    expect(monday, lessThan(sunday));
    expect(monday, lessThan(tuesday));
    expect(first, moreOrLessEquals(tuesday, epsilon: 1));
    expect(
      find
          .text('S')
          .evaluate()
          .every((e) => tester.getCenter(find.byWidget(e.widget)).dx > monday),
      isTrue,
    );
  });

  // Build log row 479: under German, screen readers heard Flutter's English
  // "Collapsed", "30000 characters remaining", "Tab 1 of 3" and "Dismiss",
  // though Flutter's German labels are in the locale's flutter map.
  testWidgets("Flutter's labels are read in the locale [I18N-004]", (
    tester,
  ) async {
    final c = _container(_release(), host: const Locale('de'));
    late MaterialLocalizations m;
    late CupertinoLocalizations k;
    await _show(
      tester,
      c,
      () => Builder(
        builder: (context) {
          m = MaterialLocalizations.of(context);
          k = CupertinoLocalizations.of(context);
          return const SizedBox();
        },
      ),
    );
    expect(m.expandedHint, 'Minimiert');
    expect(m.collapsedHint, 'Maximiert');
    expect(m.expansionTileCollapsedHint, 'Zum Maximieren doppeltippen');
    expect(
      m.remainingTextFieldCharacterCount(30000),
      'Noch 30.000\u00a0Zeichen',
    );
    expect(m.remainingTextFieldCharacterCount(1), 'Noch 1\u00a0Zeichen');
    expect(k.tabSemanticsLabel(tabIndex: 1, tabCount: 3), 'Tab\u00a01 von 3');
    expect(k.expandedHint, 'Minimiert');
    expect(k.timerPickerHourLabel(2), 'Stunden');
  });

  // A dialog route is built in the navigator, above the page's locale: its
  // barrier was labelled "Dismiss" under German (build log row 479).
  testWidgets("a dialog's barrier is labelled in the locale [I18N-004]", (
    tester,
  ) async {
    final c = _container(_release(), host: const Locale('de'));
    late BuildContext page;
    await _show(
      tester,
      c,
      () => Builder(
        builder: (context) {
          page = context;
          return const SizedBox();
        },
      ),
    );
    final navigator = Navigator.of(page).context;
    final dialog = PluxRouteSpec(
      name: 'd',
      presentation: PluxPresentation.dialog,
      builder: (_) => const SizedBox(),
    ).toRoute<void>(navigator);
    expect((dialog as DialogRoute<void>).barrierLabel, 'Schließen');
    final sheet = PluxRouteSpec(
      name: 's',
      presentation: PluxPresentation.bottomSheet,
      builder: (_) => const SizedBox(),
    ).toRoute<void>(navigator);
    expect(
      (sheet as ModalBottomSheetRoute<void>).barrierLabel,
      MaterialLocalizations.of(page).scrimLabel,
    );
  });

  // Build log row 475: the German date wheel read "Dezember / Fri 11 / 2026".
  testWidgets("the Cupertino date picker's days, order and labels are the "
      "locale's [I18N-004] [I18N-011]", (tester) async {
    late CupertinoLocalizations l;
    Widget probe() => Builder(
      builder: (context) {
        l = CupertinoLocalizations.of(context);
        return const SizedBox();
      },
    );
    await _show(
      tester,
      _container(_release(), host: const Locale('de')),
      probe,
    );
    expect(l.datePickerDayOfMonth(11, DateTime.friday), 'Fr 11');
    expect(l.datePickerDayOfMonth(11), '11');
    expect(l.datePickerDateOrder, DatePickerDateOrder.dmy);
    expect(
      l.datePickerDateTimeOrder,
      DatePickerDateTimeOrder.date_time_dayPeriod,
    );
    expect(l.datePickerHourSemanticsLabel(9), '9\u00a0Uhr');
    expect(l.datePickerMinuteSemanticsLabel(1), '1\u00a0Minute');
    expect(l.datePickerMinuteSemanticsLabel(5), '5\u00a0Minuten');
    expect(l.timerPickerHourLabel(2), 'Stunden');
    expect(l.timerPickerMinuteLabel(2), 'Min.');
    await _show(tester, _container(_release()), probe);
    expect(l.datePickerDayOfMonth(11, DateTime.friday), 'Fri 11');
    expect(l.datePickerDateOrder, DatePickerDateOrder.mdy);
    expect(l.datePickerMinuteSemanticsLabel(5), '5 minutes');
    await _show(
      tester,
      _container(_release(), host: const Locale('ar')),
      probe,
    );
    expect(l.datePickerDayOfMonth(11, DateTime.friday), 'الجمعة 11');
  });

  testWidgets('a German Cupertino date wheel shows day, month, year with '
      'German weekdays [I18N-004]', (tester) async {
    final c = _container(_release(), host: const Locale('de'));
    await _show(
      tester,
      c,
      () => SizedBox(
        height: 300,
        child: CupertinoDatePicker(
          mode: CupertinoDatePickerMode.date,
          showDayOfWeek: true,
          initialDateTime: DateTime(2026, 12, 11),
          onDateTimeChanged: (_) {},
        ),
      ),
    );
    expect(find.text('Fr 11'), findsOneWidget);
    expect(find.text('Fri 11'), findsNothing);
    final day = tester.getCenter(find.text('Fr 11')).dx;
    final month = tester.getCenter(find.text('Dezember').first).dx;
    final year = tester.getCenter(find.text('2026').first).dx;
    expect(day, lessThan(month));
    expect(month, lessThan(year));
  });

  testWidgets('the app calendar is in scope below the host [I18N-011]', (
    tester,
  ) async {
    final c = _container(
      _release(calendar: 'ethiopic'),
      host: const Locale('am', 'ET'),
    );
    await _show(tester, c, _Counter.new);
    expect(_text(tester, 'calendar'), 'ethiopic');
  });

  testWidgets('without a Localizations ancestor the host brings its own '
      '[I18N-004]', (tester) async {
    final c = _container(_release(), host: const Locale('de'));
    late WidgetsLocalizations seen;
    late Locale locale;
    await tester.pumpWidget(
      UncontrolledProviderScope(
        container: c,
        child: Consumer(
          builder: (context, ref, _) => PluxLocaleHost(
            state: ref.watch(localeControllerProvider),
            child: Builder(
              builder: (context) {
                seen = WidgetsLocalizations.of(context);
                locale = Localizations.localeOf(context);
                return const SizedBox();
              },
            ),
          ),
        ),
      ),
    );
    await tester.pump();
    await tester.pump();
    expect(locale, const Locale('de'));
    expect(seen, isA<WidgetsLocalizations>());
  });
}
